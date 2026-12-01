//! The citizen read-out shared by the inspector and the person pane, and the
//! person pane itself.

use bevy_egui::egui;
use nd_minds::Personality;
use nd_sim::citizens::TravelMode;
use nd_sim::{Activity, Citizen, CitizenId, World};

use super::hint;
use super::fmt::capitalise;
use crate::camera::{CameraFly, CameraFollow, CameraMode};
use crate::sim::Sim;
use crate::tools::{Selection, ToolState};

/// Who they are, what they are doing and where they are going, their means
/// and their current thought: the block both the inspector and the person
/// pane open with.
fn citizen_summary(ui: &mut egui::Ui, w: &World, id: nd_sim::CitizenId, c: &Citizen) {
    let name_of = |b: Option<nd_sim::BuildingId>| b.and_then(|b| w.buildings.get(b)).map(|b| b.name.as_str());
    let home = name_of(c.home).unwrap_or("none");
    let work = name_of(c.work).unwrap_or("unemployed");
    let via_transit = name_of(c.transit.map(|t| t.target));
    let destination = match &c.activity {
        Activity::Traveling { to, .. } | Activity::Driving { to, .. } => name_of(*to).or(via_transit),
        Activity::Waiting { .. } | Activity::Riding { .. } | Activity::OnTrain { .. } => via_transit,
        _ => None,
    };
    let rent = c.home.and_then(|h| w.buildings.get(h)).map_or(0.0, |b| b.rent);
    let how = if c.mode == TravelMode::Bike && c.activity.is_traveling() { "  ·  by bike" } else { "" };

    ui.label(egui::RichText::new(Personality::from_seed(c.seed).summary()).small());
    look_line(ui, c);
    let _ = (destination, how);
    // [r19-ui] Home and work are buttons at the top of the pane when they
    // exist; the line says only what is missing.
    if c.home.is_none() || c.work.is_none() {
        ui.label(format!("home: {home}  ·  work: {work}"));
    }
    // [r19-staff] What they do there: "Truck driver at Vantage Freight".
    if let Some(job) = c.work.and_then(|b| w.buildings.get(b)).map(|b| match c.role {
        Some(r) => format!("{} at {}", r.label(), b.name),
        None => format!("Works at {}", b.name),
    }) {
        // [r25-realmin] "7 min to work": the measured trip in real minutes,
        // as the person feels it (the clock runs 15 times faster than the
        // traffic), and when they set off before a shift, on the clock.
        let to_work = c.work_trip_minutes();
        let job = if to_work > 0 { format!("{job}  ·  {} min to work, sets off {} before the shift", w.config.real_minutes_shown(to_work), super::fmt::hours_min(c.shift_lead() as u64)) } else { job };
        ui.label(egui::RichText::new(job).color(super::IVORY));
    }
    // [economy] the art scene's people
    if nd_sim::world::is_artist(c) {
        let studio = c.work.and_then(|b| w.buildings.get(b)).and_then(|b| b.business.as_ref()).is_some_and(|z| matches!(z.kind, nd_sim::BusinessKind::ArtStudio | nd_sim::BusinessKind::Gallery));
        ui.label(egui::RichText::new(if studio { "Artist, working in the art scene" } else { "Artist, painting after a day job" }).small().color(egui::Color32::from_rgb(220, 150, 255)));
    }
    ui.label(format!(
        "mood {:.0}%  ·  satiety {:.0}%  ·  {} class  ·  arrived day {}",
        c.mood * 100.0,
        c.satiety * 100.0,
        c.class().label(),
        super::fmt::day(c.arrived_tick)
    ));
    // [r24-stress] "stressed: noisy street, 90-minute commute, night shifts".
    if let Some(line) = c.stress.line() {
        let col = if c.stress.level >= nd_sim::stress::STRESSED { egui::Color32::from_rgb(255, 140, 90) } else { egui::Color32::from_rgb(230, 200, 120) };
        let mut text = format!("{line}  ({:.0}%)", c.stress.level * 100.0);
        if c.stress.off_sick(w.clock.day()) {
            text += "  ·  off sick today";
        }
        ui.label(egui::RichText::new(text).color(col));
    }
    ui.label(format!(
        "income ${:.0}/day  ·  rent ${:.0}/day  ·  savings ${:.0}{}",
        c.income,
        rent,
        c.savings,
        if c.rent_stress_days > 0 { format!("  ·  rent stress {}d", c.rent_stress_days) } else { String::new() }
    ));
    // [r21-homeless] Notice to leave their home.
    if let Some(n) = c.household.and_then(|h| w.households.get(h)).and_then(|h| h.notice) {
        let left = n.days_left(w.clock.day());
        ui.label(egui::RichText::new(format!("eviction notice: {left} day{} left ({})", if left == 1 { "" } else { "s" }, n.reason.label())).color(egui::Color32::from_rgb(255, 140, 90)));
    }
    ui.label(format!(
        "meals at home {:.0}{}  ·  {}  ·  {}",
        c.groceries,
        if c.hungry_days > 0 { format!("  ·  hungry {}d", c.hungry_days) } else { String::new() },
        if c.owns_car { "owns a car" } else { "no car" },
        if c.owns_bike { "owns a bike" } else { "no bike" }
    ));
    // [bike-parking] Where the bike is.
    if let Some(at) = w.bike_whereabouts(id) {
        ui.label(egui::RichText::new(format!("bike: {at}")).small());
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new(format!("“{}”", c.thought)).italics().color(egui::Color32::from_rgb(220, 190, 140)));
}

/// [clarity] What they are doing, large: "Going home to Habitat 21F", the
/// place a button that selects it, and where they set off from. Returns
/// the building picked.
fn activity_heading(ui: &mut egui::Ui, w: &World, id: CitizenId) -> Option<nd_sim::BuildingId> {
    let line = w.activity_line(id);
    if line.is_empty() {
        return None;
    }
    let mut pick = None;
    let col = egui::Color32::from_rgb(120, 220, 255);
    ui.label(egui::RichText::new(capitalise(&line)).font(crate::ui::theme::lead()).color(col).strong());
    let from = w.citizen_origin(id);
    let to = w.citizen_destination(id);
    if from.is_some() || to.is_some() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Some(f) = &from {
                ui.label(egui::RichText::new("coming from").small().weak());
                if place_button(ui, f) {
                    pick = f.building;
                }
            }
            if let Some(t) = &to {
                ui.label(egui::RichText::new(if from.is_some() { "— going to" } else { "going to" }).small().weak());
                if place_button(ui, t) {
                    pick = t.building;
                }
            }
        });
    }
    pick
}

/// [clarity] A journey's end as a small button (selectable when it is a
/// building or a vehicle), or plain text. True when clicked.
pub fn place_button(ui: &mut egui::Ui, p: &nd_sim::world::Place) -> bool {
    if p.building.is_some() || p.car.is_some() {
        ui.add(egui::Button::new(egui::RichText::new(&p.label).small().color(super::IVORY)).small()).on_hover_text("Select it").clicked()
    } else {
        ui.label(egui::RichText::new(&p.label).small());
        false
    }
}

/// [looks] A small painted figure in their colours beside a line saying
/// what they look like.
fn look_line(ui: &mut egui::Ui, c: &Citizen) {
    use nd_sim::looks::{skin_srgb, Outfit, HairStyle, COLORS};
    let a = c.appearance();
    let rgb = super::theme::rgb_u8;
    let fav = a.fav.map(|i| rgb(COLORS[(i as usize).min(COLORS.len() - 1)].srgb));
    let skin = rgb(skin_srgb(a.genes.skin));
    let hair = rgb(a.shown_hair(c.age).srgb());
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(30.0, 56.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        // [sc-people] By height in metres (stature is now the mesh scale,
        // about 0.94 for an average grown-up): the average grown-up at
        // 1/1.1 of the box as before, the tallest at the top.
        let s = (a.height_m(c.age) / nd_sim::looks::ADULT_MEAN_M / 1.1).clamp(0.4, 1.0);
        let h = rect.height() * s / 1.1;
        let foot = rect.bottom();
        let cx = rect.center().x;
        let y = |f: f32| foot - h * f;
        let w = |f: f32| rect.width() * f;
        let r = |x0: f32, y0: f32, x1: f32, y1: f32| egui::Rect::from_min_max(egui::pos2(cx + x0, y(y0)), egui::pos2(cx + x1, y(y1)));
        let legs = match a.outfit { Outfit::Suit => fav[0], Outfit::Dress => skin, _ => fav[1] };
        let arms = if matches!(a.outfit, Outfit::Tee | Outfit::Dress) { skin } else { fav[0] };
        p.rect_filled(r(-w(0.2), 0.48, w(0.2), 0.0), 1.0, legs);
        p.rect_filled(r(-w(0.36), 0.82, -w(0.22), 0.47), 1.0, arms);
        p.rect_filled(r(w(0.22), 0.82, w(0.36), 0.47), 1.0, arms);
        let torso_bottom = match a.outfit { Outfit::Coat => 0.27, Outfit::Dress => 0.25, _ => 0.47 };
        p.rect_filled(r(-w(0.24), 0.82, w(0.24), torso_bottom), 1.0, fav[0]);
        p.rect_filled(r(-w(0.25), 0.5, w(0.25), 0.46), 0.0, fav[1]);
        p.rect_filled(r(-w(0.15), 1.0, w(0.15), 0.84), 2.0, skin);
        match a.style {
            HairStyle::Bald => {}
            HairStyle::Afro => { p.rect_filled(r(-w(0.24), 1.08, w(0.24), 0.92), 4.0, hair); }
            HairStyle::Mohawk => { p.rect_filled(r(-w(0.04), 1.06, w(0.04), 0.97), 0.0, hair); }
            HairStyle::Long => { p.rect_filled(r(-w(0.17), 1.03, w(0.17), 0.97), 2.0, hair); p.rect_filled(r(-w(0.19), 0.99, -w(0.13), 0.8), 0.0, hair); p.rect_filled(r(w(0.13), 0.99, w(0.19), 0.8), 0.0, hair); }
            HairStyle::Bun => { p.rect_filled(r(-w(0.16), 1.02, w(0.16), 0.96), 2.0, hair); p.circle_filled(egui::pos2(cx, y(1.05)), w(0.08), hair); }
            HairStyle::Buzz => { p.rect_filled(r(-w(0.155), 1.005, w(0.155), 0.97), 1.0, hair); }
            HairStyle::Short => { p.rect_filled(r(-w(0.165), 1.03, w(0.165), 0.95), 2.0, hair); }
        }
        ui.add(egui::Label::new(egui::RichText::new(a.describe(c.age, c.class())).small()).wrap());
    });
}

/// The spotlight checkbox, written back only when it changes.
/// [r7-sim-thread] Writes the city only when ticked (it is drawn every frame).
fn spotlight_toggle(ui: &mut egui::Ui, w: &mut crate::sim_thread::SimCore, id: CitizenId, label: &str) {
    let Some(was) = w.citizens.get(id).map(|c| c.spotlight) else { return };
    let mut spotlight = was;
    if ui.checkbox(&mut spotlight, label).changed() {
        if let Some(c) = w.citizens.get_mut(id) {
            c.spotlight = spotlight;
        }
    }
}

/// One memory line: day, time, text.
fn memory_line(ui: &mut egui::Ui, m: &nd_sim::Memory) {
    ui.label(egui::RichText::new(format!("d{} {}  {}", super::fmt::day(m.tick), super::fmt::hhmm(m.tick), m.text)).small());
}

/// A draggable window on the selected citizen: who they are, what they are
/// doing, where they are going, and everything they remember. The star keeps
/// them in City Data's People, Favourites; closing the pane deselects them.
/// `content` is the map area between the bars the window stays inside.
pub fn pane(ctx: &egui::Context, sim: &mut Sim, tools: &mut ToolState, selection: &mut Selection, flags: &mut super::UiFlags, content: egui::Rect, cam: (&mut CameraFollow, &mut CameraFly, &mut CameraMode), mut committee: Option<&mut crate::committee::CommitteeRt>) {
    let (follow, fly, mode) = cam;
    let Selection::Citizen(id) = *selection else { return };
    if !sim.world.citizens.contains_key(id) {
        return;
    }
    let is_fav = tools.favorites.contains(&id);
    let mut toggle_fav = false;
    let mut go_to: Option<nd_sim::BuildingId> = None;
    let mut go_person: Option<CitizenId> = None;
    let mut open = true;
    let title = sim.world.citizens[id].name.clone();
    egui::Window::new(egui::RichText::new(title).color(super::IVORY).strong())
        .id(egui::Id::new("person_pane"))
        .open(&mut open)
        .default_pos(egui::pos2(content.right() - 372.0, content.top() + 12.0))
        .default_width(340.0)
        .constrain_to(content)
        .resizable(false)
        .show(ctx, |ui| {
            let star = if is_fav { "★ favourite" } else { "☆ favourite" };
            ui.horizontal(|ui| {
                if ui.selectable_label(is_fav, star).on_hover_text("Keep this person in the favourites list (City Data, People, Favourites)").clicked() {
                    toggle_fav = true;
                }
                // [voices] Their diary of today, beside the pane.
                super::diary::button(ui);
                // [talk] Chat with them, in the pane.
                if committee.is_some() {
                    super::talk::button(ui);
                }
                if ui.small_button("Flag for Claude (F8)").on_hover_text("Bookmark this person with a note; the remote API's `flags` command lists it").clicked() {
                    flags.want_flag = true;
                }
            });
            // [camera] Follow, zoom to, a gift; their places as buttons.
            ui.horizontal(|ui| {
                super::follow::camera_buttons(ui, sim, Selection::Citizen(id), follow, fly, mode);
                if let Some(msg) = super::follow::gift_button(ui, sim, id, false) {
                    flags.message = msg;
                }
            });
            if let Some(b) = places_row(ui, &sim.world, id) {
                go_to = Some(b);
            }
            ui.separator();
            if let Some(open) = committee.as_deref_mut().and_then(|rt| rt.talk_open_request.take()) {
                super::talk::set_open(ui.ctx(), open);
            }
            if let Some(rt) = committee.as_deref_mut().filter(|_| super::talk::is_open(ui.ctx())) {
                super::talk::section(ui, &mut sim.world, rt, id);
                ui.separator();
            }
            let w = &sim.world;
            if let Some(b) = activity_heading(ui, w, id) {
                go_to = Some(b);
            }
            citizen_summary(ui, w, id, &w.citizens[id]);
            super::estate::citizen_line(ui, w, id);
            // [ledger] The household's purse and their own pocket.
            if let Some(h) = w.citizens[id].household.filter(|h| w.households.contains_key(*h)) {
                super::ledger::account_section(ui, w, nd_sim::bank::Account::Household(h), "household purse");
            }
            super::ledger::account_section(ui, w, nd_sim::bank::Account::Person(id), "pocket");
            spotlight_toggle(ui, &mut sim.world, id, "Spotlight: route through the LLM mind");
            ui.separator();
            // [r7-citizen-story] Where the car is, and the trips of today and yesterday.
            if let Some(b) = travel_section(ui, &sim.world, id) {
                go_to = Some(b);
            }
            ui.separator();
            super::places::citizen_places(ui, &sim.world, id);
            // [social] Friends, rivals, groups, conversations.
            match super::social::citizen_social(ui, &sim.world, id) {
                Some(super::social::Pick::Citizen(c)) => go_person = Some(c),
                Some(super::social::Pick::Building(b)) => go_to = Some(b),
                None => {}
            }
            let c = &sim.world.citizens[id];
            hint(ui, &format!("memories, newest first ({})", c.memories.len()));
            egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                for m in c.memories.iter().rev() {
                    memory_line(ui, m);
                }
            });
        });
    if toggle_fav {
        if is_fav {
            tools.favorites.retain(|f| *f != id);
        } else {
            tools.favorites.push(id);
        }
    }
    if !open {
        *selection = Selection::None;
    }
    if let Some(b) = go_to {
        *selection = Selection::Building(b);
    }
    if let Some(c) = go_person {
        *selection = Selection::Citizen(c);
    }
}

/// [r7-citizen-story] The car's whereabouts and the travel history: each
/// trip of today and yesterday, newest first, as "08:47 from → to" (the
/// places buttons selecting their buildings), then why, how, how long and
/// what happened on the way. Returns the building picked.
fn travel_section(ui: &mut egui::Ui, w: &World, id: CitizenId) -> Option<nd_sim::BuildingId> {
    let mut pick = None;
    if let Some(car) = w.car_whereabouts(id) {
        let trouble = car.starts_with("in the pound") || car.starts_with("on a tow truck") || car.contains("clamped") || car.contains("ticketed") || car.contains("banned");
        let col = if trouble { egui::Color32::from_rgb(255, 150, 90) } else { egui::Color32::from_rgb(170, 200, 220) };
        ui.label(egui::RichText::new(format!("car: {car}")).small().color(col));
    }
    let trips = w.travel_history(id, 2);
    hint(ui, &format!("travel, today and yesterday, newest first ({})", trips.len()));
    if trips.is_empty() {
        ui.label(egui::RichText::new("No trips recorded yet.").small().weak());
        return pick;
    }
    let today = w.clock.day();
    egui::ScrollArea::vertical().id_salt("travel_history").max_height(170.0).show(ui, |ui| {
        for t in trips.iter().rev() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let day = if t.depart / 1440 == today { String::new() } else { "yday ".into() };
                ui.label(egui::RichText::new(format!("{day}{}", super::fmt::hhmm(t.depart))).small().monospace().weak());
                for (b, label, arrow) in [(t.from, &t.from_label, false), (t.to, &t.to_label, true)] {
                    if arrow {
                        ui.label(egui::RichText::new("→").small());
                    }
                    match b.filter(|b| w.buildings.contains_key(*b)) {
                        Some(b) => {
                            if ui.add(egui::Button::new(egui::RichText::new(label).small().color(super::IVORY)).small()).on_hover_text("Select it").clicked() {
                                pick = Some(b);
                            }
                        }
                        None => {
                            ui.label(egui::RichText::new(label).small());
                        }
                    }
                }
            });
            let took = match t.minutes {
                Some(m) if t.cut_short => format!("{m} min, then went elsewhere"),
                Some(m) => format!("{m} min"),
                None => "under way".into(),
            };
            let mut line = format!("{}  ·  {}  ·  {took}", t.why, nd_sim::world::mode_words(&t.modes));
            for e in &t.events {
                line.push_str("  ·  ");
                line.push_str(e);
            }
            let col = if t.events.is_empty() { egui::Color32::from_rgb(190, 190, 200) } else { egui::Color32::from_rgb(255, 190, 120) };
            ui.label(egui::RichText::new(line).small().color(col));
            ui.add_space(2.0);
        }
    });
    pick
}

/// [camera] Home, work and anything they own as buttons in the pins'
/// colours, each selecting its building (the same as clicking its pin).
fn places_row(ui: &mut egui::Ui, w: &World, id: CitizenId) -> Option<nd_sim::BuildingId> {
    let holdings = w.holdings_of(id);
    if holdings.is_empty() {
        return None;
    }
    let mut pick = None;
    // [r19-ui] A landlord's dozen "Owns" buttons pushed what they are doing
    // below the fold: show home and work and the first three owned, the rest
    // behind "+N more".
    const OWNS_SHOWN: usize = 3;
    let more_id = egui::Id::new(("person_owns_more", id));
    let show_all = ui.ctx().data(|d| d.get_temp::<bool>(more_id)).unwrap_or(false);
    let owned_total = holdings.iter().filter(|(_, h)| *h == nd_sim::Holding::Owns).count();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut owned_seen = 0;
        for (b, h) in holdings {
            if h == nd_sim::Holding::Owns {
                owned_seen += 1;
                if !show_all && owned_seen > OWNS_SHOWN {
                    continue;
                }
            }
            let Some(name) = w.buildings.get(b).map(|x| x.name.as_str()) else { continue };
            let [r, g, bl] = crate::marks::holding_rgb(h);
            let col = egui::Color32::from_rgb(r, g, bl);
            let icon = if h == nd_sim::Holding::Owns { "★ " } else { "" };
            let text = egui::RichText::new(format!("{icon}{}: {name}", capitalise(h.label()))).small().color(col);
            if ui.add(egui::Button::new(text).stroke(egui::Stroke::new(1.0, col.gamma_multiply(0.6)))).on_hover_text("Select this building (its pin is on the map)").clicked() {
                pick = Some(b);
            }
        }
        if owned_total > OWNS_SHOWN {
            let label = if show_all { "fewer".to_string() } else { format!("+{} more", owned_total - OWNS_SHOWN) };
            if ui.small_button(label).clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(more_id, !show_all));
            }
        }
    });
    // [rich] Everything they own in one line: properties (each pinned on
    // the map) and the cars, the one they drive and those in the garage.
    let owns = w.holdings_of(id).iter().filter(|(_, h)| *h == nd_sim::Holding::Owns).count();
    let spares = w.spare_cars_of(id);
    if owns > 1 || !spares.is_empty() {
        let drives = w.citizens.get(id).is_some_and(|c| c.car.is_some());
        let garage = spares.first().and_then(|v| w.vehicles.cars.get(*v)).and_then(|c| c.spot()).and_then(|s| s.building).and_then(|b| w.buildings.get(b)).map(|b| b.name.clone());
        let mut bits = vec![format!("owns {owns} propert{} (pinned on the map)", if owns == 1 { "y" } else { "ies" })];
        // [sweep-sim] What the holdings paid them yesterday: rent, a share of profit.
        let earns = w.investment_income(id);
        if earns >= 0.5 {
            bits.push(format!("${earns:.0} a day from them (rent, profit share)"));
        }
        if !spares.is_empty() {
            let at = garage.map_or(String::new(), |g| format!(" at {g}"));
            let k = spares.len();
            bits.push(if drives { format!("{} cars: one driven, {k} in the garage{at}", k + 1) } else { format!("{k} car{} in the garage{at}", super::fmt::s(k)) });
        }
        ui.label(egui::RichText::new(bits.join("  ·  ")).small().color(egui::Color32::from_rgb(255, 215, 120)));
    }
    pick
}
