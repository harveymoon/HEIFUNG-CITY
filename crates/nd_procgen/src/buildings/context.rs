//! What a style generator is handed: the context and the extras.

use super::*;

/// Everything a style generator needs.
#[derive(Clone)]
pub struct Ctx<'a> {
    pub frame: Frame,
    pub rules: &'a LandUseRules,
    pub style: &'a TierStyle,
    pub palette: &'a Palette,
    pub land_use: LandUse,
    pub tier: Tier,
    pub floors: u8,
    /// 0 = pristine, 1 = ruined.
    pub wear: f32,
    /// Bounding-rectangle footprint size after inset.
    pub fw: f32,
    pub fd: f32,
    /// Exact parcel outline in lot coordinates, counter-clockwise.
    pub lot_poly: Vec<Vec2>,
    /// Buildable footprint: the parcel inset by the land use's setback.
    pub poly: Vec<Vec2>,
    pub seed: u64,
    /// For parking lots: share of bays holding a car.
    pub parking: Option<f32>,
    /// Share of the building's electricity demand met: dark windows when low.
    pub powered: f32,
    /// For parks: the sim's plan of paths, benches and features.
    pub park: Option<ParkLayout>,
    /// For stations and yards: the track and platform beside the lot.
    pub rail: Option<RailLink>,
    /// Wind farm rotors are left out for the renderer to spin.
    pub animated_rotors: bool,
    /// A solar or wind plant whose parcel is one of several touching ones:
    /// drawn as part of the whole field (see [`PlantField`]).
    pub field: Option<&'a PlantField>,
    /// Tower crane heads are left out of the mesh and handed over in
    /// `Geometry::cranes` for the renderer to slew (see [`CraneRig`]).
    pub animated_cranes: bool,
    /// Window lights are switched by the renderer from occupancy: nearly
    /// every window is drawn as a marked light over its glass (see
    /// `parts::window_light`), and `lit_chance` ignores power.
    pub dynamic_lights: bool,
    /// [r25-art] What lights the rooms: the colour of every lit pane
    /// (`parts::window_light`).
    pub room_light: RoomLight,
    /// [r25-art] Share of panes that keep the look's own colour among the
    /// lamps (a story's accent; 0 for none).
    pub light_accent: f32,
    /// A grid battery: its size, share full and flow (MW, positive
    /// delivering), for the module count and the status lights.
    pub battery: Option<(nd_sim::BatteryKind, f32, f32)>,
    /// [plant-scale] See [`Extras::plant_scale`].
    pub plant_scale: f32,
    /// [waterfront] See [`Extras::shore`].
    pub shore: Option<ShoreLook>,
    /// [attractions] See [`Extras::pier`].
    pub pier: Option<nd_sim::attractions::PierDeck>,
    /// [parks] See [`Extras::park_look`].
    pub park_look: Option<super::park::ParkLook>,
    /// [K34] The real boxes a Stacks home is built from, in building order.
    pub boxes: Vec<nd_sim::containers::BoxFace>,
    /// [K34] A depot's stacks are the renderer's (see `Extras::real_boxes`).
    pub real_boxes: bool,
    /// [r5-layered] See [`Extras::overhead`].
    pub overhead: Vec<[Vec2; 4]>,
    /// [r5-trash] See [`Extras::waste_fill`].
    pub waste_fill: f32,
    /// [r6-architects] See [`Extras::site`].
    pub site: Option<super::architects::SiteLook>,
    /// [r14-materials] See [`Extras::site_pile`].
    pub pile: Vec<nd_sim::market::Resource>,
    /// [r23-islands] See [`Extras::site_by_water`] and [`Extras::site_crew`].
    pub by_water: bool,
    pub crew: u8,
    /// [r25-quickfix] See [`Extras::site_clear`].
    pub crane_clear: f32,
    /// [r17-logos] See [`Extras::ads`].
    pub ads: Option<crate::ads::AdSource<'a>>,
    /// [r17-logos] See [`Extras::own`].
    pub own: Option<&'a crate::ads::Ad>,
    /// [r22-signs] What the style's own sign boards say: the businesses in
    /// the building, each once (see [`SignPlan`]).
    pub signs: SignPlan<'a>,
    /// [r19-nature] See [`Extras::ground`].
    pub ground: Option<GroundSource<'a>>,
    /// [r25-dense] See [`Extras::split`] and [`Extras::rooftop`].
    pub split: u8,
    pub rooftop: u8,
    /// [r34-trees] (fix pass 2) The wild trees the builder means to keep
    /// (lot coordinates, see [`Extras::kept_trees`]): the garden dressing
    /// gives way to them.
    pub kept: Vec<Vec2>,
    /// [r34-trees] See [`Extras::keep_trees`].
    pub keep: f32,
    /// [r46-estates] A building site nobody works at any more: no crew, no
    /// truck, its netting in rags, weeds in the yard.
    pub idle: bool,
    /// [r42-look] (B22) The debris netting of a tower going up
    /// (`coat::Coat::netting`; green without a coat).
    pub net: [f32; 3],
    /// [r42-density] The lot's edges along a street, lot coordinates (see
    /// [`Extras::street_edges`]).
    pub street_edges: Vec<[Vec2; 2]>,
}

/// [r19-nature] The ground under a world point, metres over the pad the
/// building is raised to (`World::lot_pad`): a nature park lies on the
/// hillside as it is, so its meadow, trails and trees follow it.
#[derive(Clone, Copy)]
pub struct GroundSource<'a>(pub &'a (dyn Fn(Vec2) -> f32 + 'a));

impl std::fmt::Debug for GroundSource<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroundSource")
    }
}

/// [r22-signs] What a building's own sign boards (`parts::sign_board`,
/// `parts::vertical_sign`, a shop row's fascia) carry, board by board in
/// the order the style draws them: the businesses in it, each on one board
/// in its own logo and lettering; an empty shop's TO LET; then, on a shop
/// or works building, a framed ad or (run down) an old word painted over;
/// on a home with no shop, nothing. Every board used to spell a random
/// trade word in one neon lettering (LOANS over a block of flats, a dozen
/// words on an office with one business). Signs follow the tenants: a
/// tenant moving in or out raises `BuildingChanged`, which redraws the
/// building with its new units.
#[derive(Clone, Debug, Default)]
pub struct SignPlan<'a> {
    /// The businesses the style's boards name, each once: the building's
    /// own business (unless its shopfront sign names it: `shopfronts`),
    /// then the tenants of units with no shopfront of their own.
    pub names: Vec<(&'a crate::logo::Mark, &'a str)>,
    /// Empty shops whose TO LET board falls to the style's boards (a
    /// shopfront whose own board `shopfronts::draw` then leaves out, or an
    /// empty shop building with no units).
    pub to_let: u8,
    /// TO LET boards the style's boards put up so far.
    let_shown: std::cell::Cell<u8>,
    /// What the boards left over carry.
    pub spare: Spare,
    /// Boards handed out so far.
    next: std::cell::Cell<u8>,
    /// Set while a style draws into a throwaway mesh (to keep its random
    /// stream): boards taken then are not used up.
    dry: std::cell::Cell<bool>,
}

/// [r22-signs] What a building's spare sign boards carry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spare {
    /// Nothing: a home, a public building, a works in good order.
    #[default]
    Nothing,
    /// Up to this many framed ads (the town's companies), then nothing.
    Ads(u8),
    /// One old trade word painted over (a run-down shop or works), then
    /// nothing.
    Ghost,
}

/// [r22-signs] One sign board's job.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Board<'a> {
    /// A business's name in its logo and lettering.
    Name(&'a crate::logo::Mark, &'a str),
    /// An empty shop: a pale board, TO LET.
    ToLet,
    /// A framed ad for a company in town.
    Ad,
    /// An old trade word, faint through fresh paint.
    Ghost,
    /// No board.
    Nothing,
}

impl<'a> SignPlan<'a> {
    /// The plan for a building drawn in `style` with `extras`.
    pub fn new(style: Style, land_use: LandUse, wear: f32, extras: &Extras<'a>) -> Self {
        use nd_sim::buildings::Occupant;
        let units = extras.units;
        // Shopfront units carry their own signs (`shopfronts::draw`, a
        // mall's fascias); an arcology hangs its shops' blades itself.
        let shop_signed = |u: &nd_sim::buildings::Unit| u.shopfront && style != Style::MegaBlock;
        let mut names: Vec<(&'a crate::logo::Mark, &'a str)> = Vec::new();
        let main_signed = units.iter().any(|u| shop_signed(u) && u.occupant == Occupant::Main);
        if let Some(own) = extras.own.filter(|_| extras.business.is_some() && !main_signed) {
            names.push((&own.mark, own.name.as_str()));
        }
        for (i, u) in units.iter().enumerate() {
            if shop_signed(u) || !matches!(u.occupant, Occupant::Tenant(_)) {
                continue;
            }
            if let Some((m, n)) = extras.shop_marks.get(i).and_then(|m| m.as_ref()) {
                if !names.iter().any(|(_, o)| *o == n.as_str()) {
                    names.push((m, n.as_str()));
                }
            }
        }
        // A shop with no business and no units in a live city is empty.
        let live = extras.ads.is_some();
        let shop_land = matches!(land_use, LandUse::Commercial | LandUse::Entertainment);
        let vacant = if style.is_mall() || style == Style::MegaBlock { 0 } else { units.iter().filter(|u| u.shopfront && u.vacant()).count() };
        let to_let = vacant.min(8) as u8 + u8::from(live && shop_land && extras.business.is_none() && units.is_empty() && extras.construction.is_none());
        let spare = match land_use {
            LandUse::Commercial | LandUse::Entertainment if wear < 0.5 => Spare::Ads(2),
            LandUse::Commercial | LandUse::Entertainment | LandUse::Industrial if wear >= 0.5 => Spare::Ghost,
            _ => Spare::Nothing,
        };
        SignPlan { names, to_let, spare, ..Default::default() }
    }

    /// The business the next board would name, without using it up (a
    /// hanging sign only takes a name it has room for).
    pub fn next_name(&self) -> Option<(&'a crate::logo::Mark, &'a str)> {
        if self.dry.get() {
            return None;
        }
        self.names.get(self.next.get() as usize).copied()
    }

    /// [r23-fix] Whether the next board has a job (`take` would not give
    /// `Nothing`), without using it up: a style that is all signs (the
    /// neon tower) hangs plain neon where the plan has nothing to say.
    pub fn has_board(&self) -> bool {
        if self.dry.get() {
            return false;
        }
        let k = self.next.get() as usize;
        if k < self.names.len() + self.to_let as usize {
            return true;
        }
        let k = k - self.names.len() - self.to_let as usize;
        match self.spare {
            Spare::Ads(n) => k < n as usize,
            Spare::Ghost => k == 0,
            Spare::Nothing => false,
        }
    }

    /// The next board's job.
    pub fn take(&self) -> Board<'a> {
        if self.dry.get() {
            return Board::Nothing;
        }
        let k = self.next.get() as usize;
        self.next.set(self.next.get().saturating_add(1));
        if let Some((m, n)) = self.names.get(k) {
            return Board::Name(m, n);
        }
        let k = k - self.names.len();
        if k < self.to_let as usize {
            self.let_shown.set(self.let_shown.get() + 1);
            return Board::ToLet;
        }
        let k = k - self.to_let as usize;
        match self.spare {
            Spare::Ads(n) if k < n as usize => Board::Ad,
            Spare::Ghost if k == 0 => Board::Ghost,
            _ => Board::Nothing,
        }
    }

    /// Whether an empty shopfront's TO LET is already up on one of the
    /// style's boards (each one answers for one shopfront).
    pub fn let_already_shown(&self) -> bool {
        let n = self.let_shown.get();
        self.let_shown.set(n.saturating_sub(1));
        n > 0
    }

    /// Run `f` with boards not used up (a draw into a throwaway mesh).
    pub fn dry<R>(&self, f: impl FnOnce() -> R) -> R {
        let was = self.dry.replace(true);
        let r = f();
        self.dry.set(was);
        r
    }
}

/// Per-building state that changes the look beyond style and condition.
#[derive(Clone, Copy, Debug)]
pub struct Extras<'a> {
    pub parking: Option<f32>,
    /// [r38-traffic] The share of a mall's own car park that is taken.
    pub own_parking: Option<f32>,
    pub plant: Option<PowerPlantKind>,
    pub powered: f32,
    pub park: Option<&'a ParkLayout>,
    /// A bus depot.
    pub depot: bool,
    pub rail: Option<&'a RailLink>,
    /// A shipping port or ferry terminal.
    pub port: Option<nd_sim::ports::PortKind>,
    /// Still being built: progress in `0..1`. The site is drawn instead of
    /// the finished style.
    pub construction: Option<f32>,
    /// Coming down: progress in `0..1`. The building (as described by the
    /// other arguments) is drawn cut down to what is left, with the
    /// demolition site around it.
    pub demolition: Option<f32>,
    /// Styles of the buildings already standing nearby (see
    /// [`StyleBook`]); the style pick clusters or contrasts with them.
    pub neighbours: &'a [Neighbour],
    /// A city service or attraction: its own style, at the placed tier.
    pub service: Option<nd_sim::services::ServiceKind>,
    /// Leave wind farm rotors out: the renderer draws and spins them.
    pub animated_rotors: bool,
    /// A solar or wind plant drawn as part of a field of touching parcels.
    pub field: Option<&'a PlantField>,
    /// Hand tower crane heads over in `Geometry::cranes` instead of
    /// drawing them, for the renderer to slew (see [`Ctx::animated_cranes`]).
    pub animated_cranes: bool,
    /// Draw window lights for the renderer to switch by occupancy (see
    /// [`Ctx::dynamic_lights`]).
    pub dynamic_lights: bool,
    /// The sim gave this tower a rooftop pad (`nd_sim::air`): a pad-capable
    /// style is picked and a helideck drawn on its roof.
    pub rooftop_pad: bool,
    /// The business on the lot: industry sub-zones have their own looks.
    pub business: Option<nd_sim::BusinessKind>,
    /// [subway] A metro station: drawn as its entrance plaza.
    pub metro: bool,
    /// [cable] A cable car station's lot: drawn as its plaza (the station
    /// itself is drawn by the app's cable renderer).
    pub cable: bool,
    /// [land] The form bought or merged plots were built in: McMansions,
    /// mansions, mega hotels and museums have their own style.
    pub form: Option<nd_sim::estate::Form>,
    /// A truck and bus lot: share of its bays in use.
    pub fleet: f32,
    /// [districts] The district architecture the building was put up in:
    /// its own style menu and palette.
    pub look: Option<nd_sim::districts::Look>,
    /// [r25-walled] The story of the district the building stands in, when
    /// it has buildings of its own beyond its look (the Walled Quarter,
    /// Afterglow Mile): `district::story_styles`, and Afterglow's warm signs.
    pub story: Option<nd_sim::stories::Story>,
    /// [r25-art] The building stands in a district whose story has its own
    /// night light (Capsule, Neo Tokyo Heights, Afterglow Mile, Foundry
    /// Row): the share of its panes that keep the look's colours (1: all
    /// of them, [`RoomLight::Own`]; the neon strip's offices and flats keep
    /// one pane in eight, see [`NEON_STRIP_ACCENT`]). `None`: no story.
    pub night_story: Option<f32>,
    /// [r25-stories] The story's landmark style when the building is its
    /// district's landmark (`World::story_landmark_style`).
    pub landmark: Option<super::Style>,
    /// [power] A grid battery: size, share full and flow (see
    /// [`Ctx::battery`]).
    pub battery: Option<(nd_sim::BatteryKind, f32, f32)>,
    /// [plant-scale] A plant's size as a share of its kind's nameplate
    /// (`World::plant_scale`): a coal or nuclear station is composed of
    /// more units, not stretched, when it is bigger.
    pub plant_scale: f32,
    /// [supertall] A league tower: its height and form.
    pub tower: Option<nd_sim::towers::Tower>,
    /// [megablocks] A mega-corp's arcology: its plan (towers, storeys).
    pub megablock: Option<nd_sim::megablock::MegaBlock>,
    /// [r46-estates] The housing estate it is a block of: its shape, colors
    /// and roof are the estate's one design (`housing.rs`).
    pub housing: Option<super::housing::BlockLook<'a>>,
    /// [r25-tall] (Harvey flag 10) Built on dear land
    /// (`Building::prime_site`): never a bottom-tier style
    /// (`choose::bottom_tier`).
    pub prime_site: bool,
    /// [r25-dense] How far its flats are split (`Building::split`): more
    /// air conditioners, caged balconies and washing poles on a walk-up.
    pub split: u8,
    /// [r25-dense] Storeys added on its roof (`Building::rooftop`, counted
    /// in its floors): a walk-up draws them as an informal shack layer.
    pub rooftop: u8,
    /// [megacorp] The owner's brand and where it is shown (`World::brand_mark`).
    pub brand: Option<nd_sim::corp::BrandMark>,
    /// [megacorp] A campus annex: its own look (`Style::for_annex`).
    pub annex: Option<nd_sim::corp::Annex>,
    /// [waterfront] Where the water is for a lot on it, and a beach's crowd.
    pub shore: Option<ShoreLook>,
    /// [attractions] A pleasure pier's deck out over the water (world
    /// coordinates, `World::attractions`): drawn on piles beyond the lot.
    pub pier: Option<&'a nd_sim::attractions::PierDeck>,
    /// [parks] (D5) A park's litter and dealers (`World::parks`).
    pub park_look: Option<super::park::ParkLook>,
    /// [tenants] The units it is let in (`nd_sim::buildings::Unit`): a sign over each
    /// shopfront.
    pub units: &'a [nd_sim::buildings::Unit],
    /// [K34] A Stacks home a stack developer built from real boxes: the
    /// records, the building and the day (for their wear). Forces the
    /// Stacks style and draws those boxes.
    pub boxes_of: Option<(&'a nd_sim::containers::Containers, nd_sim::BuildingId, i64)>,
    /// [K34] A depot whose boxes are real (`nd_sim::containers`): its
    /// stacks are left out and their slots handed to the renderer
    /// (`Geometry::box_slots`), which stands the boxes stored there.
    pub real_boxes: bool,
    /// [r5-layered] The footprints of the raised decks over the lot (world
    /// coordinates, `undercroft::deck_quads`): a park plants no tree and
    /// puts up no wheel or bandstand under one.
    pub overhead: &'a [[Vec2; 4]],
    /// [r5-trash] A landfill's share full (`World::landfill_fill`): its
    /// mound grows with it.
    pub waste_fill: f32,
    /// [r6-architects] What lies off an architects' landmark's site: the
    /// water or the fall it turns toward (`architects::site_look`).
    pub site: Option<super::architects::SiteLook>,
    /// [r11-lot-memory] Old signs painted over on the front (a shop that
    /// changed trade or shut): `crate::lot_memory::ghost_signs`.
    pub ghost_signs: &'a [crate::lot_memory::GhostSign],
    /// [r14-builders] A building site's builder: its vans' colour (linear
    /// RGB) and whether it is a firm in town (its lorry stands on site too).
    pub site_builder: Option<([f32; 3], bool)>,
    /// [r14-builders] The company's fleet colour (linear RGB) for a yard
    /// whose vans, sign band and lorries wear it (a builder, a merchant).
    pub fleet_colour: Option<[f32; 3]>,
    /// [r14-materials] What a building site's stockpile holds now, the
    /// biggest pile first (`World::site_pile_goods`): its stacks are drawn
    /// as those materials. Empty: the old mixed stacks.
    pub site_pile: &'a [nd_sim::market::Resource],
    /// [r23-islands] A building site no road reaches (its loads come by
    /// works barge): no mixer truck or builder's van, a crawler crane
    /// brought over on the barge, stacks and crew on the slab when the
    /// lot has no yard.
    pub site_by_water: bool,
    /// [r23-islands] The crew a site has hired (drawn while it has one,
    /// also while it waits for materials).
    pub site_crew: u8,
    /// [r25-quickfix] PT31-19: the top (m over this lot's pad) of the
    /// tallest other building a tower crane's jib could swing over from
    /// this site (within [`super::CRANE_SWEEP`]):
    /// the mast is raised so the jib clears it. 0: nothing near.
    pub site_clear: f32,
    /// [r17-logos] Where the building's billboards and LED screens get
    /// their ads (`ads::ads_for` over the world); `None`: fictional
    /// brands (`ads::fallback_ads`).
    pub ads: Option<crate::ads::AdSource<'a>>,
    /// [r17-logos] By unit (as `units`): the business's mark and trading
    /// name for its shop sign (`ads::shop_marks`); empty: plain signs.
    pub shop_marks: &'a [Option<(crate::logo::Mark, String)>],
    /// [r17-logos] The business in the building (its trading name and
    /// mark, `ads::ad_of`): its sign boards and hanging signs spell it.
    pub own: Option<&'a crate::ads::Ad>,
    /// [r18-detail] The cars parked on the lot and its decks are left out
    /// of the mesh as `Geometry::parked` (the city draws them as vehicles,
    /// near model close up) rather than baked in (previews, the viewer).
    pub live_parked: bool,
    /// [bike-parking] A public bike park the player placed, and its size.
    pub bike_park: Option<nd_sim::bike_parking::BikeParkSize>,
    /// [r34-wild] A campground (`nd_sim::wild`).
    pub campground: bool,
    /// [r19-nature] The ground under the lot over its pad, for a nature
    /// park (None: level at the pad, as previews draw it).
    pub ground: Option<GroundSource<'a>>,
    /// [r34-trees] (fix pass 2) The wild trees standing on the lot that its
    /// development keeps (world coordinates, chosen before the lot is laid
    /// out: `terrain::forest::kept_spots`). The house, its yard and drive
    /// still clear what they stand on; the garden's own dressing (sheds,
    /// pools, beds, washing lines, planted trees) is laid out round the
    /// rest. Empty: nothing kept (previews, the tests, open land).
    pub kept_trees: &'a [Vec2],
    /// [r34-trees] (fix pass 2) The share of its wild trees the lot keeps
    /// (`World::keep_trees_share`): from a half up, a garden in the woods
    /// leaves out the planted trees, beds and washing line.
    pub keep_trees: f32,
    /// [r42-look] The building's own coat (`StyleBook::coat`): its walls,
    /// glass and roofs are painted with it when it is finished. `None`: the
    /// style's own colors (previews, services, landmarks).
    pub coat: Option<super::coat::Coat>,
    /// [r42-look] Days since it was built: its coat dirties with them.
    pub age_days: f32,
    /// [r42-density] The edges of the lot that run along a street (world
    /// coordinates, `nd_sim::zoning::street_edges`), for a podium tower's
    /// shops on both streets of a corner. Empty: only its front.
    pub street_edges: &'a [[Vec2; 2]],
}

impl Default for Extras<'_> {
    fn default() -> Self {
        Self { prime_site: false, split: 0, rooftop: 0, plant_scale: 1.0, parking: None, own_parking: None, plant: None, powered: 1.0, park: None, depot: false, rail: None, port: None, construction: None, demolition: None, neighbours: &[], service: None, animated_rotors: false, field: None, animated_cranes: false, dynamic_lights: false, business: None, fleet: 0.5, rooftop_pad: false, look: None, story: None, night_story: None, landmark: None, metro: false, cable: false, battery: None, form: None, tower: None, megablock: None, brand: None, annex: None, shore: None, pier: None, park_look: None, units: &[], boxes_of: None, real_boxes: false, overhead: &[], waste_fill: 0.0, site: None, ghost_signs: &[], site_pile: &[], site_by_water: false, site_crew: 0, site_clear: 0.0, site_builder: None, fleet_colour: None, ads: None, shop_marks: &[], own: None, live_parked: false, bike_park: None, campground: false, ground: None, kept_trees: &[], keep_trees: 0.0, coat: None, age_days: 0.0, street_edges: &[], housing: None }
    }
}

/// The rules, tier look and palette a building is drawn with: the land
/// use's and the tier's own, or a district look's tint of them.
#[derive(Clone, Copy)]
pub struct Finish<'a> {
    pub rules: &'a LandUseRules,
    pub style: &'a TierStyle,
    pub palette: &'a Palette,
}

impl<'a> Ctx<'a> {
    /// The context `style` is drawn in on `lot`: the lot's frame and
    /// outline, the footprint inset by the land use's setback, and the
    /// extras that change the look. Rail styles without a railway get a
    /// stand-in track behind the lot, parks without a plan the sim's
    /// single-lot plan.
    #[allow(clippy::too_many_arguments)]
    pub fn new(lot: &Lot, style: Style, land_use: LandUse, floors: u8, tier: Tier, condition: f32, seed: u64, finish: Finish<'a>, extras: &Extras<'a>) -> Self {
        let (frame, lot_poly) = Frame::lot_local(lot);
        let r = finish.rules;
        let poly = parts::offset_poly(&lot_poly, r.inset);
        Ctx {
            fw: (frame.width - 2.0 * r.inset).max(4.0),
            fd: (frame.depth - 2.0 * r.inset).max(4.0),
            frame,
            rules: r,
            style: finish.style,
            palette: finish.palette,
            land_use,
            tier,
            floors: floors.max(1),
            wear: (1.0 - condition).clamp(0.0, 1.0),
            lot_poly,
            poly,
            seed,
            // A truck lot shows its fleet the way a car park shows its cars.
            parking: extras.parking.or((style == Style::TruckLot).then_some(extras.fleet)),
            powered: extras.powered,
            rail: extras.rail.cloned().or_else(|| style.rail_kind().map(|k| super::back_edge_link(lot, k))),
            park: if land_use == LandUse::Park || matches!(style, Style::ScrubLot | Style::Garden | Style::Plaza) {
                Some(extras.park.cloned().unwrap_or_else(|| nd_sim::park::plan_single(lot, tier)))
            } else if let Some(k) = extras.service.filter(|k| k.has_grounds()) {
                // [attractions] A landmark's own walkways (the sim's plan,
                // or the same plan made here for a preview).
                extras.park.cloned().or_else(|| nd_sim::attractions::plan_grounds(k, lot, extras.pier))
            } else {
                None
            },
            animated_rotors: extras.animated_rotors,
            field: extras.field,
            animated_cranes: extras.animated_cranes,
            dynamic_lights: extras.dynamic_lights,
            room_light: {
                use nd_sim::BusinessKind as B;
                // Venues, landmarks, plants and the stories with their own
                // night light keep the style's colours.
                let venue = matches!(extras.business, Some(B::Venue | B::BeachBar | B::PierRestaurant | B::SeafoodRestaurant | B::Gallery | B::ArtStudio));
                let own = extras.night_story.is_some_and(|k| k >= 1.0) || venue || style.is_attraction() || extras.plant.is_some() || extras.metro || extras.cable;
                RoomLight::of(land_use, floors, own, matches!(extras.business, Some(B::Hotel | B::BeachResort)))
            },
            light_accent: extras.night_story.unwrap_or(0.0).clamp(0.0, 1.0),
            battery: extras.battery,
            plant_scale: extras.plant_scale,
            shore: extras.shore,
            pier: extras.pier.cloned(),
            park_look: extras.park_look,
            boxes: extras.boxes_of.map(|(c, b, day)| c.home_faces(b, day)).unwrap_or_default(),
            real_boxes: extras.real_boxes,
            overhead: extras.overhead.to_vec(),
            waste_fill: extras.waste_fill,
            site: extras.site,
            pile: extras.site_pile.to_vec(),
            by_water: extras.site_by_water,
            crew: extras.site_crew,
            crane_clear: extras.site_clear,
            ads: extras.ads,
            own: extras.own,
            signs: SignPlan::new(style, land_use, (1.0 - condition).clamp(0.0, 1.0), extras),
            ground: extras.ground,
            split: extras.split,
            rooftop: extras.rooftop,
            kept: extras.kept_trees.iter().map(|&p| frame.to_local(p)).collect(),
            keep: extras.keep_trees,
            idle: extras.housing.is_some_and(|b| b.estate.state == nd_sim::housing::HousingState::Stopped),
            net: extras.coat.map_or([0.18, 0.32, 0.22], |k| k.netting()),
            street_edges: extras.street_edges.iter().map(|e| e.map(|p| frame.to_local(p))).collect(),
        }
    }
}

impl Ctx<'_> {
    pub fn fh(&self) -> f32 {
        self.rules.floor_height
    }

    pub fn height(&self) -> f32 {
        self.floors.max(1) as f32 * self.fh()
    }

    /// Chance a window is lit, clamped so rule files cannot push it past 1.
    pub fn lit_chance(&self) -> f32 {
        if self.dynamic_lights {
            // Most windows can light; which ones do is the renderer's call.
            return (0.92 * (1.0 - 0.3 * self.wear)).clamp(0.0, 1.0);
        }
        (self.style.lit_chance * (1.0 - 0.8 * self.wear) * self.powered.clamp(0.08, 1.0)).clamp(0.0, 1.0)
    }

    /// Whether a lot-local point lies on the parcel. World points go through
    /// `Frame::to_local` first (or `park::Park::inside_world`).
    /// [r34-trees] (fix pass 2) A kept wild tree's trunk stands within `r`
    /// m of lot-local `p` (see [`Extras::kept_trees`]).
    pub fn near_kept(&self, p: Vec2, r: f32) -> bool {
        self.kept.iter().any(|q| q.distance_squared(p) < r * r)
    }

    /// [r34-trees] (fix pass 2) A kept wild tree's trunk stands in the
    /// lot-local outline `poly` or within `margin` m of it.
    pub fn kept_in(&self, poly: &[Vec2], margin: f32) -> bool {
        self.kept.iter().any(|&q| point_in_polygon(q, poly) || parts::distance_to_boundary(q, poly) < margin)
    }

    /// [r34-trees] (fix pass 2) The run of a fence or hedge from `a` to `b`
    /// (lot coordinates) in pieces that leave a gap of `gap` m either side
    /// of every kept wild tree's trunk standing within `gap` of it (the
    /// fence stops at the tree); pieces under 0.4 m are left out. A lot
    /// that keeps no trees gets the whole run.
    pub fn kept_runs(&self, a: Vec2, b: Vec2, gap: f32) -> Vec<(Vec2, Vec2)> {
        let len = a.distance(b);
        if self.kept.is_empty() || len < 1e-3 {
            return vec![(a, b)];
        }
        let d = (b - a) / len;
        let mut cuts: Vec<(f32, f32)> = self
            .kept
            .iter()
            .filter_map(|&q| {
                let t = (q - a).dot(d);
                let off = (q - a - d * t).length();
                (off < gap && t > -gap && t < len + gap).then(|| {
                    let half = (gap * gap - off * off).max(0.0).sqrt();
                    (t - half, t + half)
                })
            })
            .collect();
        cuts.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut out = Vec::new();
        let mut from = 0.0f32;
        for (c0, c1) in cuts {
            if c0 - from >= 0.4 {
                out.push((a + d * from, a + d * c0.min(len)));
            }
            from = from.max(c1);
        }
        if len - from >= 0.4 {
            out.push((a + d * from, b));
        }
        out
    }

    /// [r34-trees] (fix pass 2) The lot keeps half or more of its wild
    /// trees and has some: a garden in the woods (no planted trees, beds or
    /// washing line of its own).
    pub fn wooded(&self) -> bool {
        self.keep >= 0.5 && !self.kept.is_empty()
    }

    pub fn inside_local(&self, p: Vec2) -> bool {
        point_in_polygon(p, &self.lot_poly)
    }

    /// Whether the straight run from `a` to `b` stays over the lot: a wire
    /// or a string of lights across a concave lot's notch would not.
    pub fn spans_lot(&self, a: Vec2, b: Vec2) -> bool {
        (0..=8).all(|k| self.inside_local(a.lerp(b, k as f32 / 8.0)))
    }

    /// Distance from the middle of a face, outward, to the lot boundary: the
    /// room a canopy, porch or forecourt has before it spills onto the street.
    pub fn reach_out(&self, face: &Face) -> f32 {
        let o = face.mid();
        let d = face.out;
        let n = self.lot_poly.len();
        let mut best = f32::MAX;
        for i in 0..n {
            let a = self.lot_poly[i];
            let b = self.lot_poly[(i + 1) % n];
            let e = b - a;
            let denom = d.perp_dot(e);
            if denom.abs() < 1e-6 {
                continue;
            }
            let t = (a - o).perp_dot(e) / denom;
            let u = (a - o).perp_dot(d) / denom;
            if t >= 0.0 && (0.0..=1.0).contains(&u) {
                best = best.min(t);
            }
        }
        if best == f32::MAX { 0.0 } else { best }
    }

    /// [r42-density] Whether a face of a building that fills its lot stands
    /// on a street: the front, or the side along a corner plot's other
    /// street ([`Extras::street_edges`]). No room beside a wall says nothing
    /// there: there is none on either side.
    pub fn on_street(&self, face: &Face) -> bool {
        face.is_front || self.street_edges.iter().any(|[a, b]| Face::from_edge(*a, *b).out.dot(face.out) > 0.95 && nd_sim::geom::project_on_segment(face.mid(), *a, *b).1.distance(face.mid()) < 3.0)
    }

    /// Faces of a lot-local polygon.
    pub fn faces(&self, poly: &[Vec2]) -> Vec<Face> {
        let n = poly.len();
        (0..n).map(|i| Face::from_edge(poly[i], poly[(i + 1) % n])).collect()
    }

    /// Index of the face of a polygon that looks at the road: the longest
    /// edge facing -v. Fences and hoardings leave that edge for the gate.
    pub fn front_face_index(&self, poly: &[Vec2]) -> Option<usize> {
        let faces = self.faces(poly);
        (0..faces.len()).max_by(|&i, &j| {
            let si = faces[i].out.dot(Vec2::new(0.0, -1.0)) * faces[i].len;
            let sj = faces[j].out.dot(Vec2::new(0.0, -1.0)) * faces[j].len;
            si.total_cmp(&sj)
        })
    }

    /// The face of a polygon that looks at the road.
    pub fn front_face(&self, poly: &[Vec2]) -> Face {
        let faces = self.faces(poly);
        self.front_face_index(poly).map(|i| faces[i]).unwrap_or(Face::from_edge(Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0)))
    }

    /// Random point inside the parcel at least `margin` from its edges.
    pub fn random_inside(&self, rng: &mut impl Rng, margin: f32) -> Option<Vec2> {
        // [r34-trees] (fix pass 2) Clear of the kept wild trees' trunks
        // (no draw changes on a lot that keeps none).
        for _ in 0..4 {
            let p = parts::random_in_poly(rng, &self.lot_poly, margin)?;
            if !self.near_kept(p, 1.5) {
                return Some(p);
            }
        }
        None
    }
}
