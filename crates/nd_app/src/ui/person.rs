//! The citizen read-out shared by the inspector and the person pane, and the
//! person pane itself.

use bevy_egui::egui;
use nd_minds::Personality;
use nd_sim::{Citizen, CitizenId, World};

use super::hint;
use super::fmt::capitalise;
use crate::camera::{CameraFly, CameraFollow, CameraMode};
use crate::sim::Sim;
use crate::tools::{Selection, ToolState};

/// [r27-panes] What they are, in one line under the name: "34, clerk at
/// Halcyon Partners  ·  high class  ·  here since day 40".
fn who_line(w: &World, c: &Citizen) -> String {
    use nd_sim::citizens::LifeStage;
    let job = c.work.and_then(|b| w.buildings.get(b)).map(|b| match c.role {
        Some(r) => format!("{} at {}", r.label().to_lowercase(), b.name),
        None => format!("works at {}", b.name),
    });
    let doing = match (c.stage(), job) {
        (_, Some(j)) => j,
        (LifeStage::Child, None) => "a child".to_string(),
        (LifeStage::Retiree, None) => "retired".to_string(),
        (LifeStage::Adult, None) if !c.can_work() => "a student".to_string(),
        (LifeStage::Adult, None) => "out of work".to_string(),
    };
    let home = if c.home.is_none() { "  ·  homeless" } else { "" };
    format!("{}, {doing}  ·  {} class{home}  ·  here since day {}", c.age, c.class().label(), super::fmt::day(c.arrived_tick))
}

/// [r27-panes] Their personality in words: the archetype and their two
/// strongest leanings ("Survivor: careful, curious").
fn personality_words(c: &Citizen) -> String {
    let p = Personality::from_seed(c.seed);
    let mut traits = [(p.sociability, "sociable"), (p.ambition, "ambitious"), (p.hedonism, "fun-loving"), (p.caution, "careful"), (p.curiosity, "curious")];
    traits.sort_by(|a, b| b.0.total_cmp(&a.0));
    let strong: Vec<&str> = traits.iter().filter(|t| t.0 >= 0.5).take(2).map(|t| t.1).collect();
    let shy = if p.sociability < 0.2 { ", keeps to themselves" } else { "" };
    if strong.is_empty() {
        format!("{}: easy-going{shy}", p.archetype)
    } else {
        format!("{}: {}{shy}", p.archetype, strong.join(", "))
    }
}

/// [r27-panes] What needs the player's eye now, under the header: an
/// eviction notice, off sick, hungry, behind on the rent.
fn person_alerts(w: &World, c: &Citizen) -> Vec<(String, egui::Color32)> {
    let mut out = Vec::new();
    if let Some(n) = c.household.and_then(|h| w.households.get(h)).and_then(|h| h.notice) {
        let left = n.days_left(w.clock.day());
        out.push((format!("Eviction notice: {left} day{} left ({})", if left == 1 { "" } else { "s" }, n.reason.label()), super::WARN));
    }
    if c.stress.off_sick(w.clock.day()) {
        out.push(("Off sick today (stress)".to_string(), super::theme::AMBER));
    }
    if c.hungry_days > 0 {
        out.push((format!("Hungry for {} day{}", c.hungry_days, if c.hungry_days == 1 { "" } else { "s" }), super::theme::AMBER));
    }
    if c.rent_stress_days > 0 {
        out.push((format!("Struggling with the rent for {} day{}", c.rent_stress_days, if c.rent_stress_days == 1 { "" } else { "s" }), super::theme::AMBER));
    }
    out
}

/// [r27-panes] The key facts, in words: mood, stress, money, food, the
/// commute and how they get about (the numbers on hover and in Details).
fn person_facts(w: &World, id: CitizenId, c: &Citizen) -> Vec<super::card::Fact> {
    use super::card::{fed_word, good_col, mood_word, Fact};
    let mut rows = vec![Fact::col("Mood", mood_word(c.mood), good_col(c.mood)).hover(format!("{:.0}%", c.mood * 100.0))];
    // [r24-stress] "a bit stressed: under the flight path, crime nearby".
    match c.stress.line() {
        Some(line) => {
            let col = if c.stress.level >= nd_sim::stress::STRESSED { egui::Color32::from_rgb(255, 140, 90) } else { egui::Color32::from_rgb(230, 200, 120) };
            rows.push(Fact::col("Stress", line, col).hover(format!("{:.0}%", c.stress.level * 100.0)));
        }
        None => rows.push(Fact::col("Stress", "calm", super::theme::GOOD)),
    }
    let rent = c.home.and_then(|h| w.buildings.get(h)).map_or(0.0, |b| b.rent);
    let money = if c.stage() == nd_sim::citizens::LifeStage::Child {
        format!("{} pocket money", super::fmt::money(c.savings as f64))
    } else {
        let earns = if c.income >= 0.5 { format!("earns {} a day", super::fmt::money(c.income as f64)) } else { "no income".to_string() };
        let rent = if rent >= 0.5 { format!(", rent {} a day", super::fmt::money(rent as f64)) } else { String::new() };
        format!("{earns}{rent}; {} saved", super::fmt::money(c.savings as f64))
    };
    rows.push(Fact::new("Money", money));
    let meals = if c.groceries >= 0.5 { format!(", {:.0} meals at home", c.groceries) } else { ", nothing in the cupboard".to_string() };
    rows.push(Fact::col("Food", format!("{}{meals}", fed_word(c.satiety)), good_col(c.satiety)).hover(format!("satiety {:.0}%", c.satiety * 100.0)));
    // [r25-realmin] "7 min to work": the measured trip in real minutes, as
    // the person feels it, and when they set off before a shift.
    if c.work.is_some() {
        let to_work = c.work_trip_minutes();
        if to_work > 0 {
            rows.push(Fact::new("Commute", format!("{} min, sets off {} before the shift", w.config.real_minutes_shown(to_work), super::fmt::hours_min(c.shift_lead() as u64))));
        }
    }
    let mut about = match (c.owns_car, c.owns_bike) {
        (true, true) => "has a car and a bike",
        (true, false) => "has a car",
        (false, true) => "has a bike",
        (false, false) => "on foot and transit",
    }
    .to_string();
    // [bike-parking] Where the bike is.
    if let Some(at) = w.bike_whereabouts(id) {
        about += &format!("; bike {at}");
    }
    rows.push(Fact::new("Gets about", about));
    rows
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
    super::card::status(ui, &line, None);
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

/// [r27-panes] The pane on the selected citizen, in the side pane's one
/// design (`ui/card.rs`): the header (name and favourite star, what they
/// are, what they are doing now and where to, any alarm), the actions
/// (Follow, Zoom to, Talk, Diary, Gift, Flag), home, work and what they own
/// as buttons, the key facts in words and their thought; then the chat when
/// Talk is on, and the sections they open: Life (job, household, money),
/// Travel, Social, Memories, Who they are, Details (the raw numbers and the
/// LLM spotlight). Closing the pane deselects them. `content` is the map
/// area between the bars the window stays inside.
pub fn pane(ctx: &egui::Context, sim: &mut Sim, tools: &mut ToolState, selection: &mut Selection, flags: &mut super::UiFlags, content: egui::Rect, cam: (&mut CameraFollow, &mut CameraFly, &mut CameraMode), mut committee: Option<&mut crate::committee::CommitteeRt>) {
    use super::card;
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
    card::show(ctx, "Person", content, &mut open, |ui| {
        // ── Header ──
        {
            let w = &sim.world;
            let c = &w.citizens[id];
            card::title_with(ui, &c.name, |ui| {
                let star = if is_fav { "★" } else { "☆" };
                if ui.selectable_label(is_fav, egui::RichText::new(star).font(super::theme::lead()).color(super::GOLD)).on_hover_text("Favourite: keep this person in City Data, People, Favourites").clicked() {
                    toggle_fav = true;
                }
            });
            card::what(ui, &who_line(w, c));
            if let Some(b) = activity_heading(ui, w, id) {
                go_to = Some(b);
            }
            for (text, col) in person_alerts(w, c) {
                card::alert(ui, &text, col);
            }
        }
        // ── Actions ──
        card::actions(ui, |ui| {
            super::follow::camera_buttons(ui, sim, Selection::Citizen(id), follow, fly, mode);
            // [talk] Chat with them, in the pane.
            if committee.is_some() {
                super::talk::button(ui);
            }
            // [voices] Their diary of today, beside the pane.
            super::diary::button(ui);
            if let Some(msg) = super::follow::gift_button(ui, sim, id, false) {
                flags.message = msg;
            }
            if ui.button("Flag (F8)").on_hover_text("Flag for Claude: bookmark this person with a note; the remote API's `flags` command lists it").clicked() {
                flags.want_flag = true;
            }
        });
        // [camera] Home, work and what they own, as buttons.
        if let Some(b) = places_row(ui, &sim.world, id) {
            go_to = Some(b);
        }
        // ── Key facts ──
        {
            let w = &sim.world;
            let c = &w.citizens[id];
            card::facts(ui, "person", person_facts(w, id, c));
            ui.add_space(2.0);
            card::quote(ui, &c.thought);
        }
        // ── Talk: the chat, while Talk is on ──
        if let Some(open) = committee.as_deref_mut().and_then(|rt| rt.talk_open_request.take()) {
            super::talk::set_open(ui.ctx(), open);
        }
        if let Some(rt) = committee.as_deref_mut().filter(|_| super::talk::is_open(ui.ctx())) {
            ui.separator();
            super::talk::section(ui, &mut sim.world, rt, id);
        }
        ui.separator();
        // ── Sections ──
        {
            let w = &sim.world;
            let c = &w.citizens[id];
            let job_note = c.work.and_then(|b| w.buildings.get(b)).map_or(String::new(), |b| b.name.clone());
            match card::section(ui, "person", "life", "Life", &job_note, true, |ui| life_section(ui, w, id)).flatten() {
                Some(super::social::Pick::Citizen(p)) => go_person = Some(p),
                Some(super::social::Pick::Building(b)) => go_to = Some(b),
                None => {}
            }
            let trips = w.travel_history(id, 2).len();
            let travel_note = format!("{trips} trip{} today and yesterday", super::fmt::s(trips));
            if let Some(b) = card::section(ui, "person", "travel", "Travel", &travel_note, false, |ui| travel_section(ui, w, id)).flatten() {
                go_to = Some(b);
            }
            let friends = w.circle_of(id).map_or(0, |k| k.friends().count());
            let known = c.places.places.len();
            let social_note = format!("{friends} friend{}, {known} place{} known", super::fmt::s(friends), super::fmt::s(known));
            let social = card::section(ui, "person", "social", "Social", &social_note, false, |ui| {
                // [social] Friends, rivals, groups, conversations.
                let pick = super::social::citizen_social(ui, w, id);
                super::places::citizen_places(ui, w, id);
                pick
            });
            match social.flatten() {
                Some(super::social::Pick::Citizen(p)) => go_person = Some(p),
                Some(super::social::Pick::Building(b)) => go_to = Some(b),
                None => {}
            }
            card::section(ui, "person", "memories", "Memories", &format!("{}", c.memories.len()), false, |ui| {
                egui::ScrollArea::vertical().id_salt("person_memories").max_height(220.0).show(ui, |ui| {
                    for m in c.memories.iter().rev() {
                        memory_line(ui, m);
                    }
                });
            });
            let words = personality_words(c);
            card::section(ui, "person", "who", "Who they are", &words, false, |ui| {
                card::line(ui, &words);
                look_line(ui, c);
            });
        }
        let details = {
            let c = &sim.world.citizens[id];
            (Personality::from_seed(c.seed).summary(), format!("mood {:.0}%  ·  satiety {:.0}%  ·  stress {:.0}%  ·  arrived day {}", c.mood * 100.0, c.satiety * 100.0, c.stress.level * 100.0, super::fmt::day(c.arrived_tick)))
        };
        card::section(ui, "person", "details", "Details", "the numbers, LLM spotlight", false, |ui| {
            card::note(ui, &details.0);
            card::note(ui, &details.1);
            spotlight_toggle(ui, &mut sim.world, id, "Spotlight: route through the LLM mind");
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

/// [r27-panes] Life: the job, the household (faces that select them) and
/// its purse, their own pocket, the art scene and a super-elite's estate.
fn life_section(ui: &mut egui::Ui, w: &World, id: CitizenId) -> Option<super::social::Pick> {
    use super::card;
    let c = &w.citizens[id];
    let mut pick = None;
    // [r19-staff] What they do there: "Truck driver at Vantage Freight".
    if let Some(job) = c.work.and_then(|b| w.buildings.get(b)).map(|b| match c.role {
        Some(r) => format!("{} at {}", r.label(), b.name),
        None => format!("Works at {}", b.name),
    }) {
        card::line(ui, &job);
    }
    // [economy] the art scene's people
    if nd_sim::world::is_artist(c) {
        let studio = c.work.and_then(|b| w.buildings.get(b)).and_then(|b| b.business.as_ref()).is_some_and(|z| matches!(z.kind, nd_sim::BusinessKind::ArtStudio | nd_sim::BusinessKind::Gallery));
        ui.label(egui::RichText::new(if studio { "Artist, working in the art scene" } else { "Artist, painting after a day job" }).color(egui::Color32::from_rgb(220, 150, 255)));
    }
    super::estate::citizen_line(ui, w, id);
    // The household: who else lives with them, as faces that select them.
    if let Some(h) = c.household.and_then(|h| w.households.get(h)) {
        let others: Vec<CitizenId> = h.members.iter().copied().filter(|m| *m != id).collect();
        if !others.is_empty() {
            card::sub(ui, &format!("LIVES WITH  ·  {}", others.len()));
            let mut sel = Selection::Citizen(id);
            crate::ui::portrait::grid(ui, w, &others, 8, &mut sel);
            if let Selection::Citizen(p) = sel {
                if p != id {
                    pick = Some(super::social::Pick::Citizen(p));
                }
            }
        }
    }
    // [ledger] The household's purse and their own pocket.
    card::sub(ui, "ACCOUNTS");
    if let Some(h) = c.household.filter(|h| w.households.contains_key(*h)) {
        super::ledger::account_section(ui, w, nd_sim::bank::Account::Household(h), "household purse");
    }
    super::ledger::account_section(ui, w, nd_sim::bank::Account::Person(id), "pocket");
    pick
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
    // [r31-people] (PT31-28) The household's boats (and the berth fee).
    for (_, text) in w.boats_of(id) {
        ui.label(egui::RichText::new(format!("Boat: {text}")).small().color(egui::Color32::from_rgb(140, 200, 230)));
    }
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
