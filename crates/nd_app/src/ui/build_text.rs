//! [r25-buildtext] What every Build window item is and why the city needs
//! it, in one table so the words are easy to edit.
//!
//! Each item has an overview (one or two plain sentences: what it is, what
//! it does for the city and its people) and, where needed, a few "good to
//! know" lines with the rules a player must know to place it well. The
//! figures (cost, upkeep, jobs, lot, coverage, beds, MW...) are in the
//! stats grid above (`build::figure_rows`), so the text never repeats them.
//! Harvey (2026-12-02): "explain a bit more what the building does and how
//! it's helpful in the city ... not repeat the cost, jobs and lot size".

use bevy_egui::egui::{self, Color32};
use nd_sim::power::BatteryKind;
use nd_sim::{LandUse, Placeable, PortKind, PowerPlantKind, RailFacility, ServiceKind};

use super::build::Item;
use super::GOLD;

/// What an item is, for the Build window's info column.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// One or two sentences: what it is and what it does for the city.
    pub overview: String,
    /// The few rules that matter when placing it (may be empty).
    pub notes: Vec<String>,
}

fn about_of(overview: &str, notes: &[&str]) -> About {
    About { overview: overview.to_string(), notes: notes.iter().map(|n| n.to_string()).collect() }
}

/// The overview text, brighter than the notes.
pub const OVERVIEW_INK: Color32 = Color32::from_rgb(240, 236, 224);
/// The good-to-know lines.
pub const NOTE_INK: Color32 = Color32::from_rgb(208, 204, 192);

/// Draw an item's text: the overview, then the good-to-know lines as
/// bullets, in the theme's body size so they read at a glance.
pub fn show(ui: &mut egui::Ui, a: &About) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(&a.overview).font(super::theme::body()).color(OVERVIEW_INK));
    if a.notes.is_empty() {
        return;
    }
    ui.add_space(6.0);
    super::section(ui, "GOOD TO KNOW");
    for n in &a.notes {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(egui::RichText::new("•").font(super::theme::body()).color(GOLD));
            ui.add(egui::Label::new(egui::RichText::new(n).font(super::theme::body()).color(NOTE_INK)).wrap());
        });
    }
}

/// The text of any item in the Build window.
pub fn about(item: Item) -> About {
    match item {
        Item::Road(label) => road(label),
        Item::Track => about_of(
            "Railway track for trains. Lay it to join your passenger stations and freight yards to the main line that already crosses the map.",
            &["Track joins only other track, so branch off the main line.", "Where it crosses a street it makes a level crossing.", "Nothing is built facing track.", "Stations and freight yards go beside it: Rail, Stations and yards."],
        ),
        Item::Zone(lu) => zone(lu),
        Item::Beach => about_of(
            "A public beach at the water's edge. On warm, dry afternoons people come to swim and lie in the sun. Open beaches lift moods and land value nearby, draw tourists and bring beach bars.",
            &[
                "Paint it on plots that run down to the water.",
                "People reach it from a street or path along it, or through a park next to it. Without a way in it stays empty.",
                "Cold, rain and night empty it. Arctic beaches stay deserted.",
                "Water fouled by dirty industry closes it.",
                "It opens once the city has finished building it.",
            ],
        ),
        Item::NationalPark => about_of(
            "A National Park: protected wild land, left as it lies like a nature park. Trails, lookouts at the best views (high ground, cliff edges), cabins to rent, a visitor centre and car park at the entrance, and rangers on the city's payroll. Locals visit it, and visitors come from out of town for its scenery. Each pays the entry fee to the city.",
            &[
                "Paint it over the wildest ground you have: cliffs, rock and woods make the scenery that draws visitors.",
                "Nothing is built on it but campgrounds. Only park roads (a lane each way) and trails cross it.",
                "On dry, windy nights a campfire can start a brush fire. Campfires are banned on high-risk days.",
            ],
        ),
        Item::NaturePark => about_of(
            "A wild park that leaves the ground as it lies: trails up to a viewpoint, woodland, shrubs and meadow. It does everything a park does, and it is the way to use hillsides too steep to build on.",
            &["Paint it on any park ground, flat or steep.", "Nothing is levelled. Trails zig-zag up the slope at a walking grade.", "A park on ground too steep to level becomes a nature park by itself."],
        ),
        Item::District => about_of(
            "A district is a named neighbourhood you paint on the map. Its story decides what grows there and how it looks, and it can have its own taxes. Use districts to give parts of the city their own character.",
            &["Drag to paint, right-drag to erase. Shift-click picks the district under the pointer.", "Standing buildings change to fit the story over a few days."],
        ),
        Item::BusLines => about_of(
            "Bus lines carry people between the stops you choose, so they can get about without a car. Good lines mean fewer cars on the streets.",
            &[
                "Buses need a bus depot first.",
                "Click streets in order to add stops. The side of the street you click is the side the buses serve.",
                "Riders pay a fare. Each bus costs its upkeep every day.",
                "Taxis run themselves: a company opens where people want cabs.",
            ],
        ),
        Item::MetroLines => about_of(
            "Metro lines run trains through tunnels between your metro stations. They move many people quickly, under the traffic.",
            &["Place two metro stations first: Transit, Metro, Metro station.", "Click the stations in order, then press Enter or Finish. Click the first station again for a loop.", "Tunnels are paid by the metre."],
        ),
        Item::CableLines => about_of(
            "A cable car carries people over hills and water where the streets have to go the long way round. A gondola is a loop of small cabins with short waits. An aerial tramway shuttles two big cabins over much longer spans.",
            &["Stations go on roofs, lots or hillsides.", "Pylons rise as needed to clear whatever is below.", "Pick gondola or aerial tramway in the Cable car line panel."],
        ),
        Item::Place(p) => placeable(p),
        Item::RailPiece(f) => placeable(Placeable::Rail(f)),
    }
}

/// The overview alone (the inspector's "what it does").
pub fn overview(p: Placeable) -> String {
    placeable(p).overview
}

fn road(label: &str) -> About {
    match label {
        "Path" => about_of(
            "A footpath for people on foot and on bikes. Use paths for short cuts between streets, through blocks and parks, so more people walk or cycle instead of driving.",
            &["Cars never use it.", "Where it meets a street it gets a zebra crossing.", "Homes may face a path.", "It climbs steep hills in steps where a street cannot."],
        ),
        "Street" => about_of(
            "The everyday road of the city. Cars, buses, bikes and people on foot all use it, and the lots along it can be zoned and built on. Most of your city hangs off streets.",
            &[
                "Pick its lanes in the options: one each way for quiet side streets, more for busy main roads.",
                "An end dropped near another road joins it at a junction.",
                "Deep enough under the ground it becomes a tunnel. High enough it becomes a viaduct on pillars.",
                "A street climbs hills up to 25%. Steeper, the options offer hairpins or a tunnel.",
            ],
        ),
        "On-ramp" => about_of(
            "A one-lane, one-way slip road that joins a street to a highway. Without ramps, cars cannot get on or off a highway.",
            &["Draw it in the direction the traffic goes.", "Where it joins a road it merges with a give way, no signals.", "An Interchange builds a full set of ramps for you."],
        ),
        "Highway" => about_of(
            "A fast road for motor traffic only, with no lots along it. It carries a lot of traffic across town quickly and takes it off your streets.",
            &["Each highway is one way: draw one for each direction, side by side.", "Traffic gets on and off only by ramps or an Interchange.", "Nothing is built facing it.", "It climbs hills only up to 7%."],
        ),
        "Interchange" => about_of(
            "A ready-made diamond junction: a street passes under the highway, with a ramp on and a ramp off each side. It joins a highway to the town in two clicks.",
            &["Click one side of the highway, then the other, where the street should cross.", "The preview shows exactly what will be built. A red pin marks anything in the way.", "The lanes you set are the cross street's."],
        ),
        "Crosswalk" => about_of(
            "Paint a crosswalk across a street where people should cross: a zebra, a push-button crossing or a footbridge. Streets get none on their own between junctions. Junctions keep theirs.",
            &[
                "Click a street to place one (choose the kind in the Road options).",
                "Drag one to move it. Click it to take it away. Undo takes back the last step.",
                "Drivers stop for people on a crosswalk. Where there is none, people jaywalk at their own risk: the Danger to people layer shows where.",
                "A junction's own crosswalks are set in the Intersection editor.",
            ],
        ),
        "Roundabout" => about_of(
            "A one-way ring where entering cars give way to the cars already on it. It keeps a busy junction moving without traffic lights.",
            &[
                "Click a junction or a road to place it. A junction's signals are removed.",
                "Size it with Ctrl+wheel or the slider, 24 to 240 m across. Rings 50 m across or more get two lanes unless you choose.",
                "The middle stays open land you can zone, build on or run roads into.",
                "Before you click, red shows the road it takes up and the buildings that would come down.",
            ],
        ),
        _ => about_of("A road. Pick its type and lanes in the options.", &[]),
    }
}

fn zone(lu: LandUse) -> About {
    match lu {
        LandUse::Residential => about_of(
            "Homes. People live here and go out to work, shop and play. The city grows when there are homes for newcomers and jobs for them to go to.",
            &["Newcomers move in when there are jobs.", "Rents follow land value: parks, schools and transit nearby raise it, noise and pollution lower it.", "Homes need a street or a path in front."],
        ),
        LandUse::Commercial => about_of(
            "Shops, offices and nightlife. They give people jobs, sell them groceries and goods, and give them somewhere to go out in the evening.",
            &["Needs a street in front.", "Pick a sub-zone in the options (neighbourhood shops, retail, offices or leisure), or leave it on auto and the city decides lot by lot."],
        ),
        LandUse::Industrial => about_of(
            "Workshops, yards and factories. They give many jobs and make the goods the shops sell and the city exports. They are noisy and dirty, so keep homes at a distance.",
            &["Needs a street in front.", "Pick a sub-zone in the options.", "Dirty industry can foul the ground and the water near it.", "A Cargo Hub nearby makes their imports cheaper."],
        ),
        LandUse::Entertainment => about_of("Bars, clubs and cinemas: nightlife and jobs, with some noise at night.", &[]),
        LandUse::Civic => about_of(
            "Public offices: town halls, courts and agencies. They give well-paid jobs and lift land value around them. A growing town needs more of them.",
            &["The bar above shows how much more the town wants."],
        ),
        LandUse::Park => about_of(
            "Open green space. People nearby come to walk, sit and play. Parks lift moods and land value around them.",
            &["It can go anywhere, rough or steep ground too.", "The city builds it and pays its upkeep."],
        ),
        #[allow(unreachable_patterns)]
        _ => about_of(lu.label(), &[]),
    }
}

/// The line every power plant shares: what happens when the city is short.
const SHORT_OF_POWER: &str = "If your plants make too little, the city buys a little power from the region. Beyond that, the cheapest districts lose power first.";

fn plant(k: PowerPlantKind) -> About {
    let site = format!("Goes {}.", k.site_hint());
    let (overview, mut notes): (&str, Vec<String>) = match k {
        PowerPlantKind::Coal => (
            "A coal-fired power plant: cheap, steady electricity day and night, whatever the weather. The price is smoke. Its haze pulls land value down over a wide area and its ash spills onto the ground nearby.",
            vec!["Put it by industry, far from homes.".into(), "The bigger the site you give it, the more it makes.".into()],
        ),
        PowerPlantKind::Solar => (
            "A solar field: rows of panels that turn to follow the sun. Clean, quiet power, but only by day and less under cloud. Batteries carry its noon surplus into the evening.",
            vec!["It fills the lot it is put on: a bigger lot makes more.".into(), "Lots that touch run as one Sunfield and make a little more each.".into(), "The Solar layer (K) shows where the sun is best.".into()],
        ),
        PowerPlantKind::Wind => (
            "A wind farm: clean power from turbines. It follows the wind, so some hours it makes plenty and some hours little.",
            vec!["It fills the lot it is put on: a bigger lot makes more.".into(), "Lots that touch run as one Wind Park and make a little more each.".into(), "Exposed, windy ground makes the most. The Wind layer (K) shows where.".into()],
        ),
        PowerPlantKind::Nuclear => (
            "A nuclear power station: a huge, steady supply day and night from one site. It is dear to build and run, and people fear living near it, so land value round it drops.",
            vec!["The bigger the site you give it, the more it makes.".into()],
        ),
        PowerPlantKind::Hydro => (
            "A hydroelectric plant with a dam across a river. Clean power that follows the river's current.",
            vec![
                format!("It needs a river or stream flowing at {:.1} m/s or more.", nd_sim::landscape::MIN_HYDRO_CURRENT),
                "After placing it, draw its dam: click the bank by the plant, then the far bank. It makes nothing until the dam stands.".into(),
                "A dam carries a footpath, never a road.".into(),
                "A bigger site holds more turbines, one to eight.".into(),
            ],
        ),
        PowerPlantKind::Tidal => ("A tidal power plant on the sea shore. Clean power that rises and falls with the two tides a day.", vec!["A bigger site holds more turbines, one to eight.".into()]),
        PowerPlantKind::Geothermal => (
            "A geothermal plant: it turns the heat under the ground into steady power, day and night. It can only stand over a hot spot.",
            vec!["Hot spots show as yellow ground with steaming vents. The resource layers (K) mark them.".into(), "The bigger the site you give it, the more it makes.".into()],
        ),
    };
    notes.insert(0, site);
    notes.push(SHORT_OF_POWER.into());
    About { overview: overview.into(), notes }
}

fn service(k: ServiceKind) -> About {
    use ServiceKind as K;
    let road = "Coverage is measured along the roads, not as the crow flies.";
    match k {
        K::Police => about_of(
            "A police station. Its patrol cars answer crimes in the area it covers, and homes there see less crime and quicker arrests.",
            &[road, "Pair it with 911 Dispatch, so calls are answered fast, and a jail, so suspects serve their time.", "Pick the size in the options, from a police post to headquarters."],
        ),
        K::Fire => about_of("A fire station. Its engines put fires out before they spread, and the buildings it covers are less likely to burn.", &[road, "Pick the size in the options, from a fire post to headquarters."]),
        K::Health => about_of(
            "A clinic or hospital. Ambulances bring the sick and injured to its beds, and the people it covers stay healthier.",
            &[road, "Pick the size in the options, from a clinic to a medical centre."],
        ),
        K::School => about_of(
            "A school. Children who live in the area it covers go there by day, and grown-ups living there earn more from night classes and a trade. Families with children look for homes near a school.",
            &[road, "A full school turns children away.", "Pick the size in the options, from a primary school to a college."],
        ),
        K::University => about_of(
            "A university campus. It takes in the town's young adults (18 to 24) and brings students from elsewhere. Cafés, pizza places, bookshops and bars near it do well.",
            &["It grows into the streets round it: it buys homes for dorms, builds offices, a theatre, sports grounds and student houses, and takes over nearby parks as plazas."],
        ),
        K::Dispatch => about_of(
            "The 911 call centre. With a dispatcher at the desk, police, fire engines and ambulances go out within minutes. Without one, emergency calls go to the slow regional line.",
            &[],
        ),
        K::Jail => about_of(
            "A jail where arrested suspects serve their time. Without one, the police can hold them only a few hours at a station and must let them go early.",
            &["Nobody wants to live next to it."],
        ),
        K::TrashDepot => about_of(
            "A depot for the garbage trucks. They empty the bins of every building in reach, from 06:00 to 18:00. Without one, only the rich pay a private hauler and everyone else's trash piles up on the pavement.",
            &[
                &format!("Its trucks take the trash to a landfill, incinerator, recycling plant or transfer station within {:.0} km.", nd_sim::waste::DUMP_REACH / 1000.0),
                "With none in reach, a contractor hauls it out of town, the dearest way.",
            ],
        ),
        K::Landfill => about_of(
            "Where the garbage trucks tip the city's rubbish, the cheapest way to get rid of it. It fills up over time, and a full landfill takes nothing more, so plan the next one.",
            &["It stinks, breeds rats that make neighbours ill and soaks the ground beneath it. Keep it well away from homes.", "People sleeping rough scavenge it at night."],
        ),
        K::Incinerator => about_of(
            "Burns the city's rubbish and turns the heat into electricity for the grid. It never fills up, but it costs more a tonne than a landfill.",
            &["Smoke from the stack settles on the ground downwind.", "A fifth of the weight is left as ash, which goes to a landfill."],
        ),
        K::RecyclingPlant => about_of(
            "Sorts the city's rubbish and recovers about two fifths of it: metal for the scrap yards, plastics for the works that use them, paper and glass sold out of town. Its sorting lines employ many people.",
            &["The rest goes on to a landfill, an incinerator or out of town."],
        ),
        K::TransferStation => about_of(
            "Packs the trucks' loads into sealed boxes and sends them out of town. It is cheapest by train or ship, so it pays once the city has a freight yard or a shipping port.",
            &[],
        ),
        K::ParkingEnforcement => about_of(
            "Traffic wardens. They patrol the streets in reach from 07:00 to 21:00 and ticket cars left at the kerb over the two-hour limit. A car still there an hour later, or parked illegally, is towed. Fines go to the treasury.",
            &["Residents parked near home have permits."],
        ),
        K::Vertiport => about_of("A base for the air-taxi company's drones. Wealthy people fly between vertiports and rooftop pads, above the traffic.", &["Rotor noise makes it a poor neighbour for homes."]),
        K::Monument => about_of("A statue or memorial on its own small square. People come to look at it, and it lifts the land value around it.", &[]),
        K::Stadium => about_of(
            "A sports stadium. Some evenings it hosts a game: crowds come, and the ticket money goes to the treasury. It lifts the land value around it.",
            &["It needs a big site: several plots are joined when it is put down, and what stood there is bought out."],
        ),
        k if k.is_landmark() => landmark(k),
        _ => about_of(k.label(), &[]),
    }
}

/// A landmark: what it is and why it is worth having; the shared rules.
fn landmark(k: ServiceKind) -> About {
    use ServiceKind as K;
    let overview = match k {
        K::ArtMuseum => "An art museum: galleries of painting, light and neon art round a sculpture court. It draws visitors by day and lifts the land value of the quarter round it.",
        K::ScienceMuseum => "A natural history and science museum, with dinosaur skeletons, a planetarium and a hall of machines. A big draw for families and tourists.",
        K::HistoryMuseum => "A museum of the city's own story and design: old street signs, models, the first tram. A steady draw for visitors.",
        K::Pier => "A pleasure pier out over the sea, with a ferris wheel, a coaster, an arcade and food stands, all neon after dark. One of the great draws for tourists, open until one in the morning.",
        K::GrandPark => "A great central park: lakes, lawns, a loop of paths, a boathouse and a glass pavilion. Free and open all hours, it lifts the land value of a wide area more than anything else.",
        K::Zoo => "A zoo: savanna, elephants, big cats, a penguin pool and an aviary round a visitors' loop. Families come by day, and it is a big draw for tourists.",
        K::Observatory => "Telescope domes on high ground with a terrace over the city. Visitors come up the hill from the afternoon, and stargazers stay into the night.",
        K::Aquarium => "An aquarium of reef fish, a shark tunnel and a glowing jellyfish hall. A big draw by day and into the evening.",
        K::BotanicalGarden => "Gardens of flower beds and pools round a great glass palm house. People come to stroll and sit, and it lifts the land value round it.",
        K::ConcertHall => "An opera and concert hall. Evening performances bring a crowd that dines and drinks nearby.",
        K::AmusementPark => "An amusement park with a coaster, a ferris wheel, a drop tower and a midway of food stands. The biggest draw for visitors, but a noisy neighbour.",
        K::ConventionCentre => "Exhibition halls for trade fairs and expos. They bring business visitors who fill the city's hotels.",
        K::Cathedral => "A stone cathedral with twin spires and a square before it. Pilgrims and sightseers come from far off.",
        K::CasinoResort => "A hotel tower over a neon casino and a pool deck, open all hours. Visitors come for the tables and the shows, though the land round it gains less than you might think.",
        K::LedgeHouse => "A famous house of stone terraces cantilevered out over water or down a slope. Guided tours by day draw architecture lovers, and it lifts the land value round it.",
        K::PrairieHall => "Long, low craft halls under deep eaves. Workshops and shows by day draw visitors and lift the land value round it.",
        K::HillChapel => "A white pilgrimage chapel of thick curved walls and coloured light. Free to visit: pilgrims and architecture lovers come from far off.",
        K::SkySlab => "A famous housing block raised on pillars, with a shopping street half way up and a roof terrace. Tours by day and a roof bar till late.",
        K::FanLibrary => "A white library whose reading hall fans out to the view. Free and open into the evening, it lifts the land value round it.",
        K::CultureHouse => "A red-brick house of culture with a fan-shaped concert hall. Concerts and talks go on into the night.",
        // A landmark added elsewhere: the sim's own line on it.
        k => nd_sim::attractions::about(k),
    };
    let mut notes = vec!["One per city.".to_string(), "It needs a big site: several plots are joined when it is put down, and what stood there is bought out.".into()];
    match k {
        K::Pier => notes.push("Only on the sea shore, with open water off it for the deck.".into()),
        K::Observatory => notes.push(format!("Only on high ground, {:.0} m or more above the middle of town. The hover says how high the ground under the pointer is.", nd_sim::attractions::OBSERVATORY_RISE)),
        _ => {}
    }
    notes.push("It draws visitors from out of town, who stay in the city's hotels.".into());
    let overview = if overview.is_empty() { k.label() } else { overview };
    About { overview: overview.into(), notes }
}

fn placeable(p: Placeable) -> About {
    match p {
        Placeable::Plant(k) => plant(k),
        Placeable::Battery(k) => {
            let size = match k {
                BatteryKind::Small => "A small grid battery.",
                BatteryKind::Medium => "A grid battery.",
                BatteryKind::Large => "A battery farm, the biggest grid battery.",
            };
            About {
                overview: format!("{size} It makes no power: it stores it. It soaks up your plants' spare power and gives it back when they fall short, so a sunny noon can light the evening and the city buys less from the region."),
                notes: vec!["It also charges from the region in the cheapest hours and gives the power back in the dearest.".into(), "Any land but parks.".into()],
            }
        }
        Placeable::Service(k, _) => service(k),
        Placeable::BusDepot => about_of(
            "Home base for the city's buses. Buses on your lines park here overnight and set out at 05:30. Without a depot, bus lines run no buses.",
            &["Any lot or unzoned ground by a street, not a park.", "Each bus costs its upkeep every day. Riders pay a fare."],
        ),
        Placeable::MetroStation => about_of(
            "A metro station: an entrance on a small plaza, the platform underground. Join stations into lines and trains carry people under the traffic. Land round a station gains value.",
            &["A station does nothing on its own: join two or more with Transit, Metro lines.", "The Central Station has a metro station below it too."],
        ),
        Placeable::ParkingLot(s) => about_of(
            if s.surface() {
                "A car park run by the city. Drivers coming to the area park here instead of circling the block for a space at the kerb, and their fees go to the treasury."
            } else {
                "A multi-storey car park run by the city: decks of spaces on a small plot. Drivers coming to the area park here instead of circling the block, and their fees go to the treasury."
            },
            &["It fills the plot it is put on: a bigger plot holds more cars and costs more.", "One put next to another city car park joins it.", "Set the fee in its inspector."],
        ),
        Placeable::Campground => about_of(
            "A campground beside a walking path or trail: tent pitches and camper pads round a loop, a host's hut and a washroom block. Locals come for a night or two away, visitors from out of town book a pitch as their bed. Each pays the nightly fee to the city. Campfires burn at the taken pitches in the evening.",
            &["It goes only where its plot touches a footpath (Path tool) or a nature park's trail.", "On a dry, windy night a campfire can start a brush fire. On high-risk days campfires are banned.", "It may go inside a National Park."],
        ),
        Placeable::BikePark(s) => about_of(
            if s.covered() {
                "A large covered bike park. Cyclists lock up here when the racks at the door are full, and ride to the stops nearby to change to the bus, metro or train. Free to use."
            } else {
                "A small bike park of open racks. Cyclists lock up here when the racks at the door are full, and ride to the stops nearby to change to the bus, metro or train. Free to use."
            },
            &["Racks fill the plot it is put on: a bigger plot holds more bikes."],
        ),
        Placeable::Toll(_) => about_of(
            "A toll plaza across a road. Every car through it pays, which brings in money and makes some drivers take another way. Use it to raise money or keep traffic off a road.",
            &[
                "Click a road: it sits across both directions on a straight stretch, with a kiosk for every lane.",
                "Lorries pay double. Buses and emergency vehicles go free.",
                "Set prices in City Data, Economy, Taxes.",
            ],
        ),
        Placeable::CargoHub => about_of(
            "A freight terminal for local businesses. Shops and factories nearby get their imports through it, instead of each ordering its own lorry from outside the city, and its vans deliver the last stretch. Fewer lorries on your roads and cheaper goods.",
            &[
                "With a shipping port or a freight yard, imports come by ship or train, for less. One close by unloads straight into the hub.",
                "The businesses' exports gather here and leave in full lorries, for a better price.",
                "Put it near your shops and industry, with a good road out of town.",
            ],
        ),
        Placeable::MilitaryBase => about_of(
            "A military base. You do not run what goes on inside, but it employs townspeople, pays the city a fee every day, and its lorries, utility vehicles and Chinooks come and go. Its noise lowers the land value round it.",
            &[
                "Click near a street: the gate goes on it and the base reaches back from it. What grew there is bought out.",
                "Step it up from its inspector: Outpost, Garrison, Base, Major base. Each step grows its ground, its jobs, its fee and its fleet.",
                "Now and then a convoy drives out through town, an exercise runs, or a Chinook flies over. The emergency airlift's Chinook flies from its pads.",
                "Its vehicles may use gravel roads and dirt tracks.",
            ],
        ),
        Placeable::Airport(s) => about_of(
            match s {
                nd_sim::airport::AirportSize::Airfield => "A regional airfield with one runway. Planes from towns off the map bring visitors for your hotels and take residents and business travellers away, more as the city grows. Dear goods such as electronics fly in and out.",
                nd_sim::airport::AirportSize::International => "An international airport with two runways, jet bridges and a cargo terminal. It brings many more visitors and travellers than an airfield, and dear goods such as electronics fly in and out.",
            },
            &[
                "It needs a big, dry site away from roads. A click fits it at the best heading and levels the field.",
                "Nothing tall may stand off the ends of the runways, and those approaches stay height-limited.",
                "Flight paths are loud and lower the land value under them.",
                "Draw a road to its forecourt to open it. Passengers also come by train, metro or bus when a stop is a short walk from the terminal.",
                "Landing and passenger fees help pay for it.",
            ],
        ),
        Placeable::Rail(f) => match f {
            RailFacility::Station => about_of(
                "A passenger station on the railway. People take the train between stations for the longer trips across town, and newcomers arrive by train.",
                &["Set beside track and a street, it joins them. Anywhere else it lays short stubs for you to join.", "Nothing runs until both its track and its street are joined. Unjoined stubs show red."],
            ),
            RailFacility::Central => about_of(
                "The city's grand terminus: intercity platforms under a glass hall, a metro station below and a bus terminal at the front. The place where trains, the metro and buses meet.",
                &["One per city.", "Lay metro lines to it with Transit, Metro lines.", "Nothing runs until both its track and its street are joined. Unjoined stubs show red."],
            ),
            RailFacility::FreightYard => about_of(
                "A rail freight yard. Once joined to the main line, the city's imports come by train for less and its exports earn more.",
                &["Lorries carry the goods between the yard and the businesses. A Cargo Hub close by takes them in straight off the train.", "Nothing runs until both its track and its street are joined. Unjoined stubs show red."],
            ),
        },
        Placeable::Dock(k) => dock(k),
    }
}

fn dock(k: PortKind) -> About {
    match k {
        PortKind::ShippingPort => about_of(
            "A container port. Ships bring the city's imports for less than lorries, and pay more for its exports.",
            &["On a wide river or the sea. It builds a pier out into the water and a street along its land side.", "A Cargo Hub close by unloads the ships straight into it."],
        ),
        PortKind::FerryTerminal => about_of(
            "A ferry terminal for people on foot. Ferries run to every other terminal on the same water, or out to elsewhere, so people can cross without the long way round by road.",
            &["At any water's edge.", "The hover says what a terminal at the pointer would carry."],
        ),
        PortKind::FerryTerminalLarge => about_of(
            "A large terminal for car ferries. Each sailing takes people and cars to the other terminals on the same water, or out to elsewhere.",
            &["Cars need a road to the terminal.", "The hover says what a terminal at the pointer would carry."],
        ),
        PortKind::MarinaSmall | PortKind::MarinaLarge => {
            let big = if k.is_large() { " Yachts come from all over town, and its clubhouse is a place to go out." } else { "" };
            About {
                overview: format!("A marina for pleasure boats. Wealthy households nearby rent its berths. It lifts the land value around it and draws seafood restaurants.{big}"),
                notes: vec!["At the water's edge. A lake will do.".into(), "The city builds the quay and pays its upkeep. An operator runs it on the berth fees.".into()],
            }
        }
        PortKind::FishingPortSmall | PortKind::FishingPortLarge => about_of(
            "A fishing port. Trawlers put out before dawn and land their catch by early afternoon. Fish sheds, a fish-stick factory and fish markets open near it, with their jobs.",
            &["At the water's edge.", "The city builds the quay and pays its upkeep. An operator sells the catch."],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::build::{figure_rows, groups, Cat};

    /// Every item the Build window offers.
    fn all_items() -> Vec<Item> {
        Cat::ALL.into_iter().flat_map(|c| groups(c).iter().flat_map(|g| g.items.iter().copied())).collect()
    }

    fn texts(a: &About) -> Vec<&str> {
        std::iter::once(a.overview.as_str()).chain(a.notes.iter().map(|n| n.as_str())).collect()
    }

    /// [r25-buildtext] Every item says what it is, in a sentence or two.
    #[test]
    fn every_build_item_has_an_overview() {
        let items = all_items();
        assert!(items.len() > 60, "the catalogue: {}", items.len());
        for item in items {
            let a = about(item);
            assert!(a.overview.trim().len() >= 40, "{item:?} has no real overview: {:?}", a.overview);
            assert!(a.overview.ends_with('.'), "{item:?}: a sentence");
            let sentences = a.overview.matches(". ").count() + 1;
            assert!(sentences <= 4, "{item:?}: an overview is short ({sentences} sentences)");
            for t in texts(&a) {
                assert!(!t.contains(';'), "{item:?}: plain sentences, no semicolons: {t}");
                assert!(!t.trim().is_empty(), "{item:?}: an empty line");
            }
        }
    }

    /// [r25-buildtext] The text never repeats the stats grid: no cost,
    /// upkeep, jobs or lot figure, and no "costs", "jobs" or "m²" talk.
    #[test]
    fn the_text_does_not_repeat_the_figures() {
        for item in all_items() {
            let a = about(item);
            let Some(p) = item.placeable() else {
                for t in texts(&a) {
                    assert!(!t.contains("costs $") && !t.contains("/day"), "{item:?}: {t}");
                }
                continue;
            };
            let mut figures = vec![format!("{:.0}", p.cost()), format!("{:.0}", p.upkeep())];
            if p.jobs() > 0 {
                figures.push(format!("{} jobs", p.jobs()));
            }
            if p.min_area() > 0.0 {
                figures.push(format!("{:.0} m", p.min_area()));
            }
            let grouped: Vec<String> = figures.iter().filter_map(|f| f.parse::<f64>().ok()).map(crate::ui::fmt::dollars).collect();
            for t in texts(&a) {
                for f in figures.iter().filter(|f| f.len() >= 3) {
                    assert!(!t.contains(f.as_str()), "{item:?} repeats {f}: {t}");
                }
                for g in &grouped {
                    assert!(!t.contains(g.as_str()), "{item:?} repeats {g}: {t}");
                }
                assert!(!t.contains("m²") && !t.contains("/day") && !t.contains("costs $"), "{item:?}: figures belong in the grid: {t}");
            }
            // Whatever the grid shows by label is not said again in words.
            let rows = figure_rows(p);
            assert!(rows.iter().any(|(l, _)| *l == "cost"), "{item:?}: a cost row");
        }
    }

    /// [r25-buildtext] No internal jargon or code names in the text.
    #[test]
    fn the_text_is_plain() {
        for item in all_items() {
            for t in texts(&about(item)) {
                for word in ["semis", "fuses", "bays", "Placeable", "ServiceKind", "_", "ticks", "[r"] {
                    assert!(!t.contains(word), "{item:?}: {word:?} in {t}");
                }
            }
        }
    }

    /// [r25-buildtext] Every item's label and text, one block each, to the
    /// file `ND_BUILD_TEXT_DUMP` names (for reviews and screenshot lists).
    #[test]
    #[ignore]
    fn dump_every_item() {
        let Ok(path) = std::env::var("ND_BUILD_TEXT_DUMP") else { return };
        let mut out = String::new();
        for cat in Cat::ALL {
            for g in groups(cat) {
                for item in g.items.iter().copied() {
                    let a = about(item);
                    out += &format!("## {} > {} > {}
{}
", cat.label(), g.name, item.label(), a.overview);
                    for n in &a.notes {
                        out += &format!("  - {n}
");
                    }
                    out += "
";
                }
            }
        }
        std::fs::write(path, out).unwrap();
    }
}
