//! The New Game window: pick a landscape preset and a climate, adjust its
//! levers (water, height variation, river branching, islands, seed, the starting highway)
//! and watch a mini-map of the result before starting over on it. A
//! starting town may be picked too: a whole example city generated on the
//! landscape (`nd_procgen::citygen`), drawn on the mini-map.
//!
//! [wizard] Step by step, none skipped: 1 the land (terrain, water,
//! climate), 2 the starting city laid on it (or the empty map), 3 the city's
//! name (required; the dice suggests one), 4 a review, then Start.
//! [r19-ui3] Picking a starting city keeps the land chosen on step 1: only
//! the Perfect AI City needs its own site, and then the player's land is
//! kept aside and comes back when another choice is picked. Back and Next move between them; Next waits until the
//! step is done ([`step_done`]). The mini-map shows on every step.

use bevy_egui::egui;
use nd_procgen::citygen::CityPreset;
use nd_sim::landscape::{Climate, Landscape, LandscapeParams, LandscapePreset, LAND_HALF};
use nd_sim::Vec2 as SVec2;

use super::{hint, section, UiCtx, GOLD, WARN};

const PREVIEW: usize = 168;

fn open_id() -> egui::Id {
    egui::Id::new("new_game_open")
}

pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(open_id()).unwrap_or(false))
}

pub fn set_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(open_id(), open));
}

/// The top-bar toggle.
pub fn toggle(ui: &mut egui::Ui) {
    let open = is_open(ui.ctx());
    if ui.selectable_label(open, "New game…").on_hover_text("Start a new city on a landscape of your choosing").clicked() {
        set_open(ui.ctx(), !open);
    }
}

/// [wizard] The steps of a new game, in order; none can be skipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Landscape,
    Town,
    /// [r25-stories] The city story.
    Story,
    Name,
    Review,
}

impl Step {
    pub const ALL: [Step; 5] = [Step::Landscape, Step::Town, Step::Story, Step::Name, Step::Review];

    pub fn label(self) -> &'static str {
        match self {
            Step::Landscape => "Land",
            Step::Town => "City",
            Step::Story => "Story",
            Step::Name => "Name",
            Step::Review => "Review",
        }
    }

    fn index(self) -> usize {
        Step::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    fn next(self) -> Step {
        Step::ALL[(self.index() + 1).min(Step::ALL.len() - 1)]
    }

    fn back(self) -> Step {
        Step::ALL[self.index().saturating_sub(1)]
    }
}

/// The levers being edited and the mini-map drawn for them.
#[derive(Clone)]
struct Draft {
    params: LandscapeParams,
    /// The starting town to generate, or an empty map.
    city: Option<CityPreset>,
    drawn: Option<(LandscapeParams, Option<CityPreset>, egui::TextureHandle, String)>,
    confirm: bool,
    /// [identity] The new city's name.
    name: String,
    /// [wizard] The step on screen.
    step: Step,
    /// [wizard] A starting city (or the empty map) was picked on its step.
    town_picked: bool,
    /// [r19-ui3] The player's own land, kept aside while a starting city
    /// that needs its own site (the Perfect AI City) is picked.
    kept_land: Option<LandscapeParams>,
    /// [r25-site] "Real place" is picked on step 1 (not made-up land).
    real: bool,
    place: super::real_place::RealPlace,
    /// [r25-stories] The city story (Random to start with).
    story: super::city_story::StoryPick,
}

impl Draft {
    fn new(params: LandscapeParams) -> Self {
        Self { params, city: None, drawn: None, confirm: false, name: String::new(), step: Step::Landscape, town_picked: false, kept_land: None, real: false, place: Default::default(), story: Default::default() }
    }

    /// [r25-site] May Next be pressed on this step? As [`step_done`], and
    /// on a real place step 1 waits for a site whose start passes the checks.
    fn done(&mut self) -> bool {
        if self.real && self.step == Step::Landscape {
            return self.place.ready();
        }
        step_done(self.step, self.town_picked || self.real, &self.name)
    }

    /// [r19-ui3] The land the player chose on step 1 (kept aside while a
    /// starting city with its own site is picked).
    fn own_land(&mut self) -> &mut LandscapeParams {
        match &mut self.kept_land {
            Some(l) => l,
            None => &mut self.params,
        }
    }

    /// [r19-ui3] Pick a starting city (or the empty map). The land is left
    /// as the player set it, unless the city needs its own site: then the
    /// player's land is kept aside, to come back with any other choice.
    fn pick_city(&mut self, city: Option<CityPreset>) {
        match city.filter(|c| needs_own_site(*c)) {
            Some(c) => {
                if self.kept_land.is_none() {
                    self.kept_land = Some(self.params.clone());
                }
                self.params = c.landscape(c.default_seed());
            }
            None => {
                if let Some(l) = self.kept_land.take() {
                    self.params = l;
                }
            }
        }
        self.city = city;
        self.town_picked = true;
    }
}

/// [r19-ui3] Whether a starting city is built for one site only: the
/// Perfect AI City's planned services, transit and districts are placed for
/// its own coast. The others are traced over whatever land they get.
fn needs_own_site(city: CityPreset) -> bool {
    city.furnished()
}

/// [r19-ui3] The kind of land a starting city was designed on, for its card.
fn made_for(city: CityPreset) -> String {
    let l = city.landscape(city.default_seed());
    if city.furnished() {
        format!("{} {}", l.climate.label().to_lowercase(), l.preset.label().to_lowercase())
    } else {
        // Climate is the player's whatever the layout: only the terrain.
        l.preset.label().to_lowercase()
    }
}

/// [wizard] Whether a step is done, so Next may be pressed: a landscape
/// always is (one is always picked), a starting city once picked, a name
/// once typed (or rolled). The review starts.
fn step_done(step: Step, town_picked: bool, name: &str) -> bool {
    match step {
        Step::Landscape | Step::Story | Step::Review => true,
        Step::Town => town_picked,
        Step::Name => !nd_sim::identity::clean_name(name).is_empty(),
    }
}

/// [identity] A name to offer for a new city, different each time.
pub fn suggest_name() -> String {
    use rand::SeedableRng;
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    nd_sim::names::city_name(&mut rand::rngs::StdRng::seed_from_u64(seed))
}

/// [r19-ui3] A wizard step and starting-city pick asked by the remote
/// `window {name: "new_game", step, city}`, applied as if clicked.
#[derive(Clone, Debug, Default)]
pub struct RemotePick {
    pub step: Option<Step>,
    /// `Some(None)`: the empty map.
    pub city: Option<Option<CityPreset>>,
    /// [r25-site] `land`: "real" (Real place) or "made_up".
    pub real: Option<bool>,
    /// [r25-site] A site file to open on the Real place screen.
    pub site: Option<std::path::PathBuf>,
    /// [r25-site] Where to put the start square (east, north; metres).
    pub offset: Option<[f32; 2]>,
    /// [r25-stories] The city story card to pick (Random or a story).
    pub story: Option<super::city_story::StoryPick>,
}

impl RemotePick {
    pub fn parse(step: Option<&str>, city: Option<&str>) -> Result<Self, String> {
        let step = match step {
            None => None,
            Some(s) => Some(match s.to_ascii_lowercase().as_str() {
                "land" | "landscape" | "1" => Step::Landscape,
                "city" | "town" | "starting_city" | "2" => Step::Town,
                "story" | "city_story" | "3" => Step::Story,
                "name" | "4" => Step::Name,
                "review" | "5" => Step::Review,
                _ => return Err(format!("unknown step {s:?}; one of land, city, story, name, review")),
            }),
        };
        let city = match city {
            None => None,
            Some("empty" | "none" | "empty_map") => Some(None),
            Some(c) => Some(Some(CityPreset::parse(c).ok_or_else(|| format!("unknown city {c:?}; empty or one of {}", CityPreset::ALL.iter().map(|c| c.key()).collect::<Vec<_>>().join(", ")))?)),
        };
        Ok(Self { step, city, ..Default::default() })
    }
}

fn remote_id() -> egui::Id {
    egui::Id::new("new_game_remote_pick")
}

/// [r19-ui3] Queue a remote pick for the next drawing of the window.
pub fn remote_pick(ctx: &egui::Context, pick: RemotePick) {
    ctx.data_mut(|d| d.insert_temp(remote_id(), pick));
}

pub fn window(ctx: &egui::Context, p: &mut UiCtx, content: egui::Rect) {
    if !is_open(ctx) {
        return;
    }
    let id = egui::Id::new("new_game_draft");
    let mut draft: Draft = ctx.data(|d| d.get_temp(id)).unwrap_or_else(|| Draft::new(p.sim.world.landscape.params.clone()));
    if let Some(pick) = ctx.data_mut(|d| d.remove_temp::<RemotePick>(remote_id())) {
        if let Some(c) = pick.city {
            draft.pick_city(c);
        }
        if let Some(s) = pick.step {
            draft.step = s;
        }
        if let Some(r) = pick.real {
            draft.real = r;
        }
        if let Some(path) = &pick.site {
            draft.real = true;
            draft.place.open(ctx, path);
        }
        if let Some(o) = pick.offset {
            draft.place.offset = o;
        }
        if let Some(st) = pick.story {
            draft.story = st;
        }
    }
    let mut open = true;
    egui::Window::new(egui::RichText::new("New game").color(GOLD))
        .open(&mut open)
        .constrain_to(content)
        .default_pos(content.center() - egui::vec2(260.0, 220.0))
        .resizable(false)
        // [r19-ui3] Room for the bar, the step row and the buttons: the
        // steps scroll in what is left (step 1 ran under the bottom panel
        // at 1268 x 800).
        .show(ctx, |ui| body(ui, p, &mut draft, (content.height() - 190.0).max(240.0)));
    if !open {
        set_open(ctx, false);
    }
    if !is_open(ctx) {
        // Next time it opens it starts again at the first step.
        draft.step = Step::Landscape;
        draft.town_picked = false;
        draft.confirm = false;
    }
    ctx.data_mut(|d| d.insert_temp(id, draft));
}

/// [wizard] The steps as a row: done ones in gold, the current one strong.
fn steps_row(ui: &mut egui::Ui, at: Step) {
    ui.horizontal(|ui| {
        for (i, s) in Step::ALL.iter().enumerate() {
            let t = egui::RichText::new(format!("{} {}", i + 1, s.label()));
            let t = if *s == at {
                t.color(GOLD).strong()
            } else if s.index() < at.index() {
                t.color(GOLD)
            } else {
                t.color(egui::Color32::from_gray(120))
            };
            ui.label(t);
            if i + 1 < Step::ALL.len() {
                ui.label(egui::RichText::new("\u{203a}").color(egui::Color32::from_gray(110)));
            }
        }
    });
    ui.separator();
}

fn body(ui: &mut egui::Ui, p: &mut UiCtx, draft: &mut Draft, max_h: f32) {
    steps_row(ui, draft.step);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(if draft.real { 310.0 } else if draft.step == Step::Story { 500.0 } else { 270.0 });
            egui::ScrollArea::vertical().id_salt("new_game_step").max_height(max_h).auto_shrink([false, true]).show(ui, |ui| match draft.step {
                Step::Landscape => landscape_step(ui, draft),
                Step::Town => town_step(ui, draft),
                Step::Story => super::city_story::story_step(ui, &mut draft.story),
                Step::Name => name_step(ui, draft),
                Step::Review => review_step(ui, draft),
            });
        });
        // [r25-site] A real place: its picture with the start square.
        if draft.real {
            ui.vertical(|ui| {
                ui.set_max_width(super::real_place::SHOWN);
                super::real_place::picture_ui(ui, &mut draft.place);
            });
            return;
        }
        // The mini-map of what would be made, on every step.
        ui.vertical(|ui| {
            ui.set_max_width(PREVIEW as f32 * 1.4);
            refresh_preview(ui.ctx(), draft);
            if let Some((_, _, tex, summary)) = &draft.drawn {
                ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(PREVIEW as f32 * 1.4, PREVIEW as f32 * 1.4)));
                hint(ui, summary);
            }
        });
    });
    ui.separator();
    if draft.confirm {
        ui.colored_label(WARN, "This throws the current city away.");
        ui.horizontal(|ui| {
            if ui.button("Start the new city").clicked() && start_draft(p, draft) {
                *draft = Draft::new(draft.own_land().clone());
                set_open(ui.ctx(), false);
            }
            if ui.button("Cancel").clicked() {
                draft.confirm = false;
            }
        });
        return;
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(draft.step != Step::Landscape, egui::Button::new("\u{2039} Back")).clicked() {
            draft.step = draft.step.back();
        }
        if draft.step == Step::Review {
            if ui.button(egui::RichText::new("Start").strong()).on_hover_text("Start the new city").clicked() {
                if p.sim.world.buildings.is_empty() && p.sim.world.citizens.is_empty() {
                    if start_draft(p, draft) {
                        *draft = Draft::new(draft.own_land().clone());
                        set_open(ui.ctx(), false);
                    }
                } else {
                    draft.confirm = true;
                }
            }
            return;
        }
        let done = draft.done();
        let r = ui.add_enabled(done, egui::Button::new(egui::RichText::new("Next \u{203a}").strong()));
        if r.clicked() {
            draft.step = draft.step.next();
        }
        if !done {
            r.on_disabled_hover_text(match draft.step {
                Step::Landscape => "Pick a site file and put the starting map where the checks pass",
                Step::Town => "Pick a starting city (or the empty map) first",
                _ => "Name the city first (the dice suggests one)",
            });
        }
    });
}

/// [wizard] Step 1: the land: the landscape preset, the climate, the
/// levers and the seed. [r19-ui3] The starting city comes on step 2 and
/// leaves all of this as set (bar the Perfect AI City, which has its own site).
fn landscape_step(ui: &mut egui::Ui, draft: &mut Draft) {
    // [r25-site] Made-up land from the generator, or a real place from a
    // site file.
    ui.horizontal(|ui| {
        if ui.selectable_label(!draft.real, "Made-up land").on_hover_text("A landscape from the game's generator: pick its kind, climate and seed").clicked() {
            draft.real = false;
        }
        if ui.selectable_label(draft.real, "Real place").on_hover_text("A real place on Earth from a site file: its ground, water, trees and climate").clicked() {
            draft.real = true;
        }
    });
    if draft.real {
        super::real_place::pick_ui(ui, &mut draft.place);
        return;
    }
    hint(ui, "Step 1 shapes the land: terrain, water and climate. Step 2 lays a starting city on it, or leaves it empty.");
    if let Some(c) = draft.city.filter(|c| draft.town_picked && needs_own_site(*c)) {
        ui.colored_label(WARN, format!("{} is picked on step 2: it builds on its own site, so the land below is kept for when you pick another starting city.", c.label()));
    }
    let land = draft.own_land();
    section(ui, "LAND: TERRAIN AND WATER");
    for preset in LandscapePreset::ALL {
        let on = land.preset == preset;
        if ui.selectable_label(on, preset.label()).on_hover_text(preset.blurb()).clicked() && !on {
            // A preset sets its own levers; the seed and the climate stay.
            *land = LandscapeParams { climate: land.climate, ..LandscapeParams::preset(preset, land.seed) };
        }
    }
    hint(ui, land.preset.blurb());
    section(ui, "CLIMATE");
    ui.horizontal_wrapped(|ui| {
        for climate in Climate::ALL {
            let on = land.climate == climate;
            if ui.selectable_label(on, climate.label()).on_hover_text(climate.blurb()).clicked() {
                land.climate = climate;
            }
        }
    });
    hint(ui, land.climate.blurb());
    levers(ui, land);
}

/// The land's levers and seed.
fn levers(ui: &mut egui::Ui, land: &mut LandscapeParams) {
    if land.preset != LandscapePreset::Flat {
        section(ui, "LAND LEVERS");
        ui.add(egui::Slider::new(&mut land.water, 0.0..=1.0).text("water"));
        ui.add(egui::Slider::new(&mut land.relief, 0.0..=1.0).text("height variation"));
        ui.add(egui::Slider::new(&mut land.branching, 0.0..=1.0).text("river branching"));
        if matches!(land.preset, LandscapePreset::Islands | LandscapePreset::Coast | LandscapePreset::Delta) {
            ui.add(egui::Slider::new(&mut land.islands, 0..=8).text("islands"));
        }
    }
    ui.horizontal(|ui| {
        ui.label("land seed");
        let mut s = land.seed as i64;
        if ui.add(egui::DragValue::new(&mut s).range(0..=999_999)).changed() {
            land.seed = s.max(0) as u64;
        }
        if ui.small_button("🎲").on_hover_text("another seed: the same kind of land, laid out differently").clicked() {
            land.seed = (land.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 20) % 1_000_000;
        }
    });
}

/// [wizard] Step 2: the empty map or a starting city, laid on the land
/// from step 1. [r19-ui3] Picking one never changes that land, bar the
/// Perfect AI City (its card says so), which has its own site.
fn town_step(ui: &mut egui::Ui, draft: &mut Draft) {
    if draft.real {
        section(ui, "STARTING CITY");
        let _ = ui.selectable_label(true, "Empty map");
        hint(ui, "A real place starts empty: the highway and the railway are routed over its ground where there is a way out by land, and the rest is yours to build. Starting cities are not laid on real places yet.");
        return;
    }
    section(ui, "STARTING CITY, ON YOUR LAND");
    if ui.selectable_label(draft.town_picked && draft.city.is_none(), "Empty map").on_hover_text("Nothing but the highway and the trunk line, on your land").clicked() {
        draft.pick_city(None);
    }
    for city in CityPreset::ALL {
        let on = draft.town_picked && draft.city == Some(city);
        let (label, tip) = if needs_own_site(city) {
            (format!("{} (own site)", city.label()), format!("{} Built on its own site ({}): your land from step 1 is kept for any other choice.", city.blurb(), made_for(city)))
        } else {
            (city.label().to_string(), format!("{} Laid on your land from step 1 (designed for {}).", city.blurb(), made_for(city)))
        };
        if ui.selectable_label(on, label).on_hover_text(tip).clicked() && !on {
            draft.pick_city(Some(city));
        }
    }
    if !draft.town_picked {
        hint(ui, "Pick one to go on. Your land from step 1 stays as it is.");
        return;
    }
    match draft.city {
        Some(city) if city.furnished() => hint(ui, &format!("{} Streets, zoning, diamond interchanges, power, police, fire, health, schools, a university, metro, buses, rail, docks, districts and 50 million in the treasury; population 0. Laying it all out takes about half a minute (the window waits). It starts a game of your own, under your name for it.", city.blurb())),
        Some(city) => hint(ui, &format!("{} Streets, zoning, interchanges and a power plant are laid out; it grows from there.", city.blurb())),
        None => hint(ui, "Every map starts with the highway and the trunk line, edge to edge; the rest is yours to build."),
    }
    let land = format!("{} {}", draft.params.climate.label().to_lowercase(), draft.params.preset.label().to_lowercase());
    match draft.city {
        Some(c) if needs_own_site(c) => {
            ui.colored_label(WARN, format!("Needs its own site: {} (land seed {}). Your land from step 1 is kept and comes back if you pick another starting city.", land, draft.params.seed));
        }
        Some(c) => hint(ui, &format!("Laid on your land: {} (land seed {}). It was designed for {}; on other land its streets follow your rivers and shores. Back changes the land.", land, draft.params.seed, made_for(c))),
        None => hint(ui, &format!("On your land: {} (land seed {}). Back changes the land.", land, draft.params.seed)),
    }
}

/// [wizard] Step 3: the city's name, required; the dice offers one.
fn name_step(ui: &mut egui::Ui, draft: &mut Draft) {
    section(ui, "CITY NAME");
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(200.0).hint_text("name your city"));
        if ui.small_button("🎲").on_hover_text("suggest a name").clicked() {
            draft.name = suggest_name();
        }
    });
    if nd_sim::identity::clean_name(&draft.name).is_empty() {
        hint(ui, "Type a name, or roll the dice for one.");
    }
    hint(ui, "Saves are listed under this name; it can be changed later in the City or Saves window.");
}

/// [wizard] Step 4: what will be made.
fn review_step(ui: &mut egui::Ui, draft: &mut Draft) {
    section(ui, "REVIEW");
    let row = |ui: &mut egui::Ui, k: &str, v: String| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(k).color(egui::Color32::from_gray(150)));
            ui.label(egui::RichText::new(v).color(GOLD));
        });
    };
    row(ui, "City", nd_sim::identity::clean_name(&draft.name));
    if draft.real {
        row(ui, "Real place", draft.place.review().unwrap_or_else(|| "no site picked".into()));
        if let Some(l) = &draft.place.loaded {
            row(ui, "Climate", format!("{} ({}), the {} look", l.summary.koppen, l.summary.koppen_name, l.summary.game_climate.label().to_lowercase()));
        }
        row(ui, "Height scale", format!("{:.2}", draft.place.vertical_scale));
        row(ui, "Starting city", "empty map".to_string());
        if let Some(e) = &draft.place.error {
            ui.colored_label(WARN, e);
        }
        hint(ui, "Start makes it; Back changes anything. The place's data is saved with the city: it loads without the file or the network.");
        return;
    }
    let site = if draft.city.is_some_and(needs_own_site) { " (the city's own site)" } else { "" };
    row(ui, "Land", format!("{} {}{site}", draft.params.climate.label(), draft.params.preset.label().to_lowercase()));
    row(ui, "Land seed", draft.params.seed.to_string());
    row(ui, "Starting city", draft.city.map_or_else(|| "empty map".to_string(), |c| c.label().to_string()));
    // [r25-stories] The city story (Random as the story it settles on for
    // this land and name), its height limit city-wide and its cautions.
    let seed = story_seed(draft);
    row(ui, "City story", super::city_story::review_text(draft.story, seed));
    super::city_story::review_cautions(ui, draft.story, seed);
    hint(ui, "Start makes it; Back changes anything.");
}

/// [r25-site] Start what the draft describes; `false` when a real place
/// could not be started (the reason is put in the draft, on the review).
/// [r25-stories] What Random is settled by: the land's seed and the name
/// (the review shows the same story Start makes).
fn story_seed(draft: &Draft) -> u64 {
    nd_sim::hash::mix(draft.params.seed, nd_sim::hash::fnv_bytes(draft.name.bytes()))
}

fn start_draft(p: &mut UiCtx, draft: &mut Draft) -> bool {
    // [r25-stories] Random settled by the land's seed and the name.
    let story = draft.story.resolve(story_seed(draft));
    if !draft.real {
        start(p, draft.params.clone(), draft.city, &draft.name, story);
        return true;
    }
    let Some((bytes, site_start)) = draft.place.start(draft.params.seed) else {
        draft.place.error = Some("pick a site file first (step 1)".into());
        return false;
    };
    match p.sim.new_game_on_site(&bytes, &site_start) {
        Ok(()) => {
            p.sim.world.set_city_story(Some(story));
            p.sim.set_city_name(&draft.name);
            let named = p.sim.world.identity.display_name().to_string();
            let label = p.sim.world.landscape.site_ground().map(|s| s.label.clone()).unwrap_or_default();
            p.flags.message = format!("New city {named} on the real place {label}");
            true
        }
        Err(e) => {
            draft.place.error = Some(e);
            draft.confirm = false;
            false
        }
    }
}

fn start(p: &mut UiCtx, params: LandscapeParams, city: Option<CityPreset>, name: &str, story: nd_sim::stories::Story) {
    let label = format!("{} {}", params.climate.label().to_lowercase(), params.preset.label().to_lowercase());
    match city {
        Some(c) => {
            p.sim.generate_city_story(c, params, Some(Some(story)));
        }
        None => {
            p.sim.new_game(params);
            p.sim.world.set_city_story(Some(story));
        }
    }
    p.sim.set_city_name(name);
    let named = p.sim.world.identity.display_name().to_string();
    p.flags.message = match city {
        Some(c) => format!("New city {named}: {} on {} landscape", c.label(), nd_sim::names::a(label)),
        None => format!("New city {named}: {label} landscape"),
    };
}

/// Draw the mini-map for the current levers when they changed: water blue,
/// land shaded by height, the highway and the railway, hot spots in yellow.
fn refresh_preview(ctx: &egui::Context, draft: &mut Draft) {
    if draft.drawn.as_ref().is_some_and(|(p, c, ..)| *p == draft.params && *c == draft.city) {
        return;
    }
    let (mut image, summary) = preview_image(&draft.params);
    if let Some(city) = draft.city {
        draw_city(&mut image, city, &draft.params);
    }
    let tex = ctx.load_texture("new_game_preview", image, egui::TextureOptions::LINEAR);
    draft.drawn = Some((draft.params.clone(), draft.city, tex, summary));
}

/// The generated town's streets over the mini-map.
fn draw_city(image: &mut egui::ColorImage, city: CityPreset, params: &LandscapeParams) {
    let land = Landscape::new(params);
    let plan = nd_procgen::citygen::generate(city, params.seed, &land);
    let span = LAND_HALF * 2.0;
    for r in &plan.roads {
        let c = match r.class {
            nd_procgen::citygen::RoadClass::Arterial => egui::Color32::from_rgb(250, 225, 150),
            _ => egui::Color32::from_rgb(215, 215, 205),
        };
        for w in r.points.windows(2) {
            let steps = (w[0].distance(w[1]) / 6.0).ceil().max(1.0) as usize;
            for k in 0..=steps {
                let q = w[0].lerp(w[1], k as f32 / steps as f32);
                let i = ((q.x + LAND_HALF) / span * PREVIEW as f32) as usize;
                let j = ((LAND_HALF - q.y) / span * PREVIEW as f32) as usize;
                if i < PREVIEW && j < PREVIEW {
                    image.pixels[j * PREVIEW + i] = c;
                }
            }
        }
    }
}

/// The mini-map for a set of levers, and a one-line summary of the map.
fn preview_image(params: &LandscapeParams) -> (egui::ColorImage, String) {
    let land = Landscape::new(params);
    let mut pixels = Vec::with_capacity(PREVIEW * PREVIEW);
    let span = LAND_HALF * 2.0;
    for j in 0..PREVIEW {
        for i in 0..PREVIEW {
            // North (+y) at the top.
            let p = SVec2::new(-LAND_HALF + (i as f32 + 0.5) / PREVIEW as f32 * span, LAND_HALF - (j as f32 + 0.5) / PREVIEW as f32 * span);
            let c = if let Some(hit) = land.water_at(p) {
                match hit.kind {
                    // Frozen lakes and the sea's edge in the Arctic.
                    nd_sim::WaterKind::Lake if params.climate == Climate::Arctic => [190, 210, 225],
                    nd_sim::WaterKind::Sea if params.climate == Climate::Arctic && land.water_distance(p) > -70.0 => [190, 210, 225],
                    nd_sim::WaterKind::Sea | nd_sim::WaterKind::Lake if params.climate == Climate::Tropical && land.water_distance(p) > -60.0 => [40, 170, 170],
                    nd_sim::WaterKind::Stream => [70, 140, 190],
                    nd_sim::WaterKind::River => [40, 105, 170],
                    nd_sim::WaterKind::Lake => [45, 110, 160],
                    nd_sim::WaterKind::Sea => [25, 70, 130],
                }
            } else if land.hot_spot_at(p).is_some_and(|h| h.pos.distance(p) < h.radius) {
                [220, 190, 60]
            } else if params.highway && ((p.y - nd_sim::landscape::HIGHWAY_Y).abs() < 14.0) {
                [235, 180, 90]
            } else if (p.y - nd_sim::rail::TRUNK_Y).abs() < 8.0 {
                [150, 150, 160]
            } else {
                let h = land.base_height(p);
                let t = (h / 60.0).clamp(0.0, 1.0);
                let basin = if p.length() < 900.0 { 1.0 } else { 0.85 };
                // The climate's ground: from dark rock to snow.
                let (lo, hi) = match params.climate {
                    Climate::Desert => ([120.0, 105.0, 70.0], [175.0, 160.0, 120.0]),
                    Climate::Temperate => ([70.0, 95.0, 55.0], [160.0, 165.0, 115.0]),
                    Climate::Tropical => ([40.0, 120.0, 45.0], [110.0, 175.0, 90.0]),
                    Climate::Arctic => ([200.0, 208.0, 220.0], [240.0, 244.0, 250.0]),
                    Climate::Volcanic => ([45.0, 50.0, 48.0], [95.0, 110.0, 85.0]),
                };
                let g = [(lo[0] + (hi[0] - lo[0]) * t) * basin, (lo[1] + (hi[1] - lo[1]) * t) * basin, (lo[2] + (hi[2] - lo[2]) * t) * basin];
                [g[0] as u8, g[1] as u8, g[2] as u8]
            };
            pixels.push(egui::Color32::from_rgb(c[0], c[1], c[2]));
        }
    }
    let streams = land.rivers.iter().filter(|r| r.stream).count();
    let rivers = land.rivers.len() - streams;
    let islands = land.sea.as_ref().map_or(0, |s| s.islands.len());
    let mut summary = format!("{rivers} river{}, {streams} stream{}, {} lake{}", super::fmt::s(rivers), super::fmt::s(streams), land.lakes.len(), super::fmt::s(land.lakes.len()));
    if land.sea.is_some() {
        summary.push_str(&format!(", sea, {islands} island{}", super::fmt::s(islands)));
    }
    summary.push_str(&format!(", {} hot spot{}", land.hot_spots.len(), super::fmt::s(land.hot_spots.len())));
    if let Some(r) = land.rivers.first() {
        summary.push_str(&format!(". Main river {:.0} m wide, {:.1} m/s.", r.width, r.current));
    }
    (egui::ColorImage { size: [PREVIEW, PREVIEW], source_size: egui::vec2(PREVIEW as f32, PREVIEW as f32), pixels }, summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [wizard] Next waits for a starting city and for a name; the steps
    /// run in order and stop at the ends.
    #[test]
    fn wizard_steps_need_their_choice() {
        assert!(step_done(Step::Landscape, false, ""));
        assert!(!step_done(Step::Town, false, "x"));
        assert!(step_done(Step::Town, true, ""));
        assert!(!step_done(Step::Name, true, ""));
        assert!(!step_done(Step::Name, true, "   \t "), "blank is no name");
        assert!(step_done(Step::Name, true, "Neon Bay"));
        assert_eq!(Step::Landscape.next(), Step::Town);
        assert_eq!(Step::Town.next(), Step::Story);
        assert_eq!(Step::Story.next(), Step::Name);
        assert!(step_done(Step::Story, true, ""));
        assert_eq!(Step::Name.next(), Step::Review);
        assert_eq!(Step::Review.next(), Step::Review);
        assert_eq!(Step::Landscape.back(), Step::Landscape);
        assert_eq!(Step::Review.back(), Step::Name);
    }

    /// [r19-ui3] Harvey: picking a preset city cleared the landscape set on
    /// step 1. Now every starting city but the one with its own site keeps
    /// the player's land exactly; that one keeps it aside and hands it back
    /// when anything else is picked, in any order.
    #[test]
    fn picking_a_city_keeps_the_players_land() {
        for preset in LandscapePreset::ALL {
            let mine = LandscapeParams { climate: Climate::Desert, water: 0.37, relief: 0.61, branching: 0.29, islands: 3, ..LandscapeParams::preset(preset, 4242) };
            let mut d = Draft::new(mine.clone());
            for city in CityPreset::ALL {
                d.pick_city(Some(city));
                assert_eq!(d.city, Some(city));
                assert!(d.town_picked);
                if needs_own_site(city) {
                    assert_eq!(d.params, city.landscape(city.default_seed()), "{city:?} builds on its own site");
                    assert_eq!(d.kept_land.as_ref(), Some(&mine), "the player's land is kept aside");
                    assert_eq!(*d.own_land(), mine);
                } else {
                    assert_eq!(d.params, mine, "{city:?} on {preset:?} changed the land");
                }
            }
            // Back from the own-site city to the empty map: the land returns.
            d.pick_city(Some(CityPreset::PerfectCity));
            d.pick_city(Some(CityPreset::PerfectCity));
            d.pick_city(None);
            assert_eq!(d.params, mine);
            assert!(d.kept_land.is_none());
            // Changing the land on step 1 while the own-site city is picked
            // edits the kept land, not the site.
            d.pick_city(Some(CityPreset::PerfectCity));
            d.own_land().water = 0.11;
            d.pick_city(Some(CityPreset::GridPlaza));
            assert_eq!(d.params.water, 0.11);
        }
        assert!(CityPreset::ALL.iter().filter(|c| needs_own_site(**c)).count() == 1, "only the Perfect AI City needs its own site");
    }

    /// [r19-ui3] The layouts that now land on the player's own land still
    /// make a town where they were not designed to (no sea, no river).
    #[test]
    fn city_presets_lay_out_on_other_land() {
        for (city, preset) in [(CityPreset::CoastalRiver, LandscapePreset::Plains), (CityPreset::OldTown, LandscapePreset::Islands), (CityPreset::GridPlaza, LandscapePreset::Flat)] {
            let params = LandscapeParams::preset(preset, 7);
            let plan = nd_procgen::citygen::generate(city, params.seed, &Landscape::new(&params));
            assert!(plan.roads.len() > 20, "{city:?} on {preset:?}: only {} roads", plan.roads.len());
        }
    }
}
