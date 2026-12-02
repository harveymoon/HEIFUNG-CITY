//! [r25-stories] The city story in the UI (Harvey 2026-12-01: "when we make
//! a new game we can pick a 'city story' or let it pick one randomly"):
//! - the New Game wizard's Story step: the twelve stories and Random, each
//!   a card with its picture and pitch (`story_step`);
//! - the District tool's City story row: change it later; it reaches new
//!   building and rebuilds, standing buildings keep their look (`city_row`);
//! - the offer on loading an older city with no story, once
//!   (`offer_window`): pick one or keep the plain city.
//!
//! The pictures are compiled in (`assets/stories/<key>.jpg`), one street of
//! each story from the test city.

use bevy_egui::egui;
use nd_sim::stories::Story;

use super::{hint, section, UiCtx, GOLD, WARN};

/// A story picked on the New Game screen: one, or Random.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoryPick {
    #[default]
    Random,
    Story(Story),
}

impl StoryPick {
    /// The story it stands for, Random settled by `seed` (the land's seed:
    /// the same land and name, the same story).
    pub fn resolve(self, seed: u64) -> Story {
        match self {
            StoryPick::Random => nd_sim::World::random_story(seed),
            StoryPick::Story(s) => s,
        }
    }
}

/// The compiled-in picture of a story (or of Random).
fn picture_bytes(key: &str) -> &'static [u8] {
    match key {
        "capsule" => include_bytes!("../../../../assets/stories/capsule.jpg"),
        "eco_village" => include_bytes!("../../../../assets/stories/eco_village.jpg"),
        "walled_quarter" => include_bytes!("../../../../assets/stories/walled_quarter.jpg"),
        "afterglow_mile" => include_bytes!("../../../../assets/stories/afterglow_mile.jpg"),
        "founders_campus" => include_bytes!("../../../../assets/stories/founders_campus.jpg"),
        "old_town_charter" => include_bytes!("../../../../assets/stories/old_town_charter.jpg"),
        "quiet_acres" => include_bytes!("../../../../assets/stories/quiet_acres.jpg"),
        "promenade" => include_bytes!("../../../../assets/stories/promenade.jpg"),
        "empire_district" => include_bytes!("../../../../assets/stories/empire_district.jpg"),
        "lantern_lanes" => include_bytes!("../../../../assets/stories/lantern_lanes.jpg"),
        "shantytown" => include_bytes!("../../../../assets/stories/shantytown.jpg"),
        "neo_tokyo_heights" => include_bytes!("../../../../assets/stories/neo_tokyo_heights.jpg"),
        _ => include_bytes!("../../../../assets/stories/random.jpg"),
    }
}

/// The picture as a texture (decoded once, kept in the context).
fn picture(ctx: &egui::Context, key: &str) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("story_picture", key.to_string()));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory(picture_bytes(key)).ok()?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let tex = ctx.load_texture(format!("story_{key}"), egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw()), egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// The hover of a story: its pitch, what it sets and, for a story with a
/// height limit, that the limit holds city-wide.
fn hover(s: Story) -> String {
    let d = s.def();
    let mut t = format!("{}\n\n{}", d.pitch, s.sets());
    if let Some(m) = d.height_limit {
        t += &format!("\n\nAs the city story its {m:.0} m height limit holds over the whole city (outside districts you paint with another story): no towers.");
    }
    t
}

/// One card: the picture, the name, the pitch's first sentence.
fn card(ui: &mut egui::Ui, key: &str, name: &str, pitch: &str, chosen: bool, tip: &str) -> bool {
    let mut clicked = false;
    let frame = egui::Frame::group(ui.style()).stroke(if chosen { egui::Stroke::new(2.0, GOLD) } else { egui::Stroke::new(1.0, egui::Color32::from_gray(70)) });
    frame
        .show(ui, |ui| {
            ui.set_width(150.0);
            ui.vertical(|ui| {
                if let Some(tex) = picture(ui.ctx(), key) {
                    let r = ui.add(egui::Image::new(&tex).fit_to_exact_size(egui::vec2(150.0, 84.0)).sense(egui::Sense::click()));
                    clicked |= r.on_hover_text(tip).clicked();
                }
                let t = egui::RichText::new(name).strong();
                clicked |= ui.selectable_label(chosen, if chosen { t.color(GOLD) } else { t }).on_hover_text(tip).clicked();
                let first = pitch.split_inclusive('.').next().unwrap_or(pitch);
                ui.label(egui::RichText::new(first).small().color(egui::Color32::from_gray(170)));
            });
        })
        .response;
    clicked
}

/// The New Game wizard's Story step: Random and the twelve stories.
pub fn story_step(ui: &mut egui::Ui, pick: &mut StoryPick) {
    section(ui, "CITY STORY");
    hint(ui, "The whole city builds in its story (looks, streets, skyline, height limit and taxes) wherever no district you paint says otherwise. It can be changed later in the District tool.");
    egui::Grid::new("story_cards").spacing([6.0, 6.0]).show(ui, |ui| {
        let mut col = 0;
        let mut put = |ui: &mut egui::Ui, done: bool| {
            col += 1;
            if col % 3 == 0 {
                ui.end_row();
            }
            done
        };
        if card(ui, "random", "Random", "One of the twelve, picked for you.", *pick == StoryPick::Random, "Let the game pick one of the twelve stories") {
            *pick = StoryPick::Random;
        }
        put(ui, true);
        for s in Story::ALL {
            if card(ui, s.key(), s.label(), s.backstory(), *pick == StoryPick::Story(s), &hover(s)) {
                *pick = StoryPick::Story(s);
            }
            put(ui, true);
        }
    });
    if let StoryPick::Story(s) = pick {
        if let Some(m) = s.def().height_limit {
            ui.colored_label(WARN, format!("{}'s height limit ({m:.0} m) holds over the whole city: no towers.", s.label()));
        }
        if !s.def().factors.industry {
            ui.colored_label(WARN, format!("{} builds no industry: zone it in a district with another story.", s.label()));
        }
    }
}

/// The District tool's City story row: the city's story, to change.
pub fn city_row(ui: &mut egui::Ui, sim: &mut crate::sim::Sim) {
    let cur = sim.world.districts.city_story();
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("City story").color(GOLD));
        let mut want = cur;
        egui::ComboBox::from_id_salt("city_story_pick").selected_text(cur.map_or("No story", |s| s.label())).show_ui(ui, |ui| {
            ui.selectable_value(&mut want, None, "No story").on_hover_text("The plain city: no looks, kits, limits or taxes outside the districts");
            for s in Story::ALL {
                ui.selectable_value(&mut want, Some(s), s.label()).on_hover_text(hover(s));
            }
        });
        if ui.small_button("Random").on_hover_text("Pick a story at random").clicked() {
            let seed = nd_sim::hash::mix(sim.world.config.seed, sim.world.clock.tick);
            want = Some(nd_sim::World::random_story(seed));
        }
        if want != cur {
            sim.world.set_city_story(want);
        }
    })
    .response
    .on_hover_text("The story of the whole city outside the districts you paint. A change reaches what is built from now on and what is rebuilt; standing buildings keep their look.");
    if let Some(c) = sim.world.districts.city.as_ref() {
        hint(ui, &format!("{}; {}", c.height_limit.map_or("no height limit".to_string(), |m| format!("{m:.0} m height limit city-wide")), c.policies.summary()));
        let b = &c.books;
        if b.levied_yesterday() != 0.0 || b.spent_yesterday() != 0.0 {
            hint(ui, &format!("city story taxes yesterday: levied ${:.0}, paid out ${:.0}", b.levied_yesterday(), b.spent_yesterday()));
        }
    }
}

/// Offered once when an older city with no story is loaded: pick one (it
/// reaches new building and rebuilds) or keep the plain city.
pub fn offer_window(ctx: &egui::Context, p: &mut UiCtx, content: egui::Rect) {
    let w = &p.sim.world;
    if w.districts.city_story_asked || w.districts.city.is_some() || p.saves.title || w.buildings.is_empty() {
        return;
    }
    let id = egui::Id::new("city_story_offer_pick");
    let mut pick: Option<Story> = ctx.data(|d| d.get_temp(id)).unwrap_or(None);
    let mut done = None;
    egui::Window::new(egui::RichText::new("A story for this city?").color(GOLD))
        .collapsible(false)
        .resizable(false)
        .constrain_to(content)
        .default_pos(content.center() - egui::vec2(220.0, 160.0))
        .show(ctx, |ui| {
            hint(ui, "Cities now have a story: the whole city builds in it wherever no district says otherwise. This city has none, so it keeps its plain look. Pick one to have new building and rebuilds take it (standing buildings keep their look), or keep the plain city. You can change it later in the District tool.");
            egui::ComboBox::from_id_salt("city_story_offer").selected_text(pick.map_or("No story (keep the plain city)", |s| s.label())).show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, None, "No story (keep the plain city)");
                for s in Story::ALL {
                    ui.selectable_value(&mut pick, Some(s), s.label()).on_hover_text(hover(s));
                }
            });
            if let Some(s) = pick {
                hint(ui, s.backstory());
            }
            ui.horizontal(|ui| {
                if ui.button(egui::RichText::new("Use this story").strong()).clicked() {
                    done = Some(pick);
                }
                if ui.button("Keep no story").clicked() {
                    done = Some(None);
                }
            });
        });
    ctx.data_mut(|d| d.insert_temp(id, pick));
    if let Some(s) = done {
        p.sim.world.set_city_story(s);
        p.flags.message = format!("City story: {}", s.map_or("No story", |s| s.label()));
    }
}
