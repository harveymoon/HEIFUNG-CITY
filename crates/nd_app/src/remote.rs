//! Remote control: a localhost HTTP JSON API for driving and inspecting the
//! running game from scripts and from the MCP server in `tools/mcp`.
//! Protocol and commands are documented in `docs/REMOTE.md`.
//!
//! Why this shape: the sim, the tools and the camera are all Bevy resources,
//! so commands have to run on the main thread. A `tiny_http` thread accepts
//! requests and parks each one, with a reply channel, in an mpsc queue;
//! `remote_commands` drains the queue once per frame in `SimSet::Input`,
//! before the player's tools, runs each command against the ECS and sends
//! the JSON reply back. The HTTP thread waits on that channel (bounded by a
//! timeout) and answers. Nothing here blocks the frame: the drain is
//! non-blocking and no lock is held across frames.
//!
//! `ND_REMOTE=0` disables the server; `ND_REMOTE_PORT` picks the port
//! (default 4817). It binds 127.0.0.1 only: the API has no authentication.

// The plumbing: the HTTP thread, the bundle commands run against, the
// dispatcher and its help.
/// [sound] The mixer, the beds' readout, WAV captures.
/// [airport] Airports: the list, placing one, the inspector card.
mod airports;
/// [r34-offroad] Gravel roads, dirt tracks and the military base.
pub(crate) mod offroad;
mod audio;
mod ctx;
mod dispatch;
mod events;
mod help;
mod server;
/// Request checks (Host, Origin, content type, body size) and the folders
/// file commands may use.
mod guard;
mod view;

// Commands, by area.
mod bus;
mod camera;
/// [laptop-nav] `nav` and `input`.
mod nav;
/// [r5-drive] Drive mode.
mod drive;
mod city;
/// [r25-stories] The city story.
mod city_story;
mod dev;
mod files;
mod flags;
mod incidents;
mod inspect;
// [r37-app] (audit 23) The one table of selection kinds.
mod select_kind;
/// [insight] History, replays and the read-only dump.
mod insight;
mod look;
mod place;
mod planning;
mod review;
mod status;
mod time;
mod tool;
mod window;
/// [viewer] `viewer` and `building_notes`.
mod viewer;

// Feature commands, report sections and inspector blocks.
/// [committee] `committee`, `committee_meeting`.
mod committee;
/// [concerns] complaints by category and city happiness.
mod concerns;
/// [megacorp] Mega-corps and universities.
mod corp;
/// [megablocks] Mega-corps' arcologies.
mod megablock;
/// [r46-estates] Housing estates: one design, many buildings.
mod housing;
/// [rail-crossing] Level crossings.
mod crossings;
mod crosswalk;
/// [directory] `directory`: City Data's Directory rows, sorted and filtered.
mod directory;
/// [districts] [tourism] `district` and `tourism`.
mod districts;
/// [economy] business pressure: what the city's businesses want
mod economy;
/// [ferry-routes] A dock's routes and `inspect {ship}`.
mod ferry;
/// [camera] `follow`, `zoom_to`, `gift`; delivery robots' detail.
mod follow;
mod grounds;
/// [pt-walk] `connectivity`: stranded areas, failed trips, their alerts.
mod connectivity;
/// [walk-crossings] `walk_crossings`: how each crossing near a point is used.
mod walk_survey;
mod history;
/// [identity] `city_name` and `game_history`.
mod identity;
mod junction;
mod land;
/// [ledger] The city's money as accounts: `ledger`.
pub(crate) mod ledger;
mod list;
mod map;
/// [events] street races, raves, road condition
mod nights;
/// [r10-worn-paths] The walking-heat field.
mod foot_wear;
mod lot_memory;
// [r12-yards]
mod yards;
/// [places] taste, favourite places, venue ratings.
mod places;
/// [land] Owners, prices, merged plots, pressure and the super-elite.
mod property;
mod report;
/// [pt-ux] The city's alerts, for the Alerts window.
pub use report::{alerts as city_alerts, Alert as CityAlert};
/// [road-inspect] A street piece in full for `inspect {road}`.
mod road;
/// [waterfront] Waterfront lots, public beaches and private jetties.
mod shore;
// [r34-wild] campgrounds, National Parks, brush fires
mod wild;
/// [dams] (H1) Hydro dam walls.
mod dams;
// [r4-tiles] Land for sale.
mod tiles;
/// [parks] (D5) Parks, clean-ups, nature preserves.
mod parks;
/// [supertall] the skyscraper league
mod skyline;
/// [social] Friends, feuds, groups.
mod social;
/// [society] crime, homelessness and trash.
mod society;
/// [r5-layered] Bays under the raised roads.
mod undercroft;
/// [r14-foodtrucks] Food trucks and street vendors.
mod food_trucks;
/// [r18-water] The residents' private boats.
mod boats;
/// [subway] The `subway` command and report section.
mod subway;
/// [cable] The `cable` command and report section.
mod cable;
mod taxes;
/// [taxis] Taxi companies and cargo hubs in the report and inspector.
mod taxis;
/// [r4-timetable] Every line's timetable and its day's timeline.
mod timetable;
/// [toll-inspect] A toll booth in full for `inspect {toll}`.
mod tolls;
mod trains;
/// [K34] Shipping containers.
mod containers;
/// [fire-scene] Emergency units: inspect, select, list.
mod units;

use bevy::prelude::*;

use crate::sim::SimSet;
use dispatch::{remote_commands, requests, Held};
use events::{log_events, record_history, EventLog};
use history::History;
use server::serve;
use window::WindowRequests;

pub use inspect::{selected_detail, selection_json_brief};
/// A key as the API writes ids ("12:1"), and a tick as `{tick, day, time}`.
pub use view::{key_from, key_str, tick_time as tick_time_json};

const DEFAULT_PORT: u16 = 4817;

pub struct RemotePlugin;

impl Plugin for RemotePlugin {
    fn build(&self, app: &mut App) {
        if std::env::var("ND_REMOTE").is_ok_and(|v| v == "0" || v.eq_ignore_ascii_case("off")) {
            info!("remote API disabled (ND_REMOTE=0)");
            return;
        }
        let port = std::env::var("ND_REMOTE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT);
        let (queue, inbox) = server::queue();
        match tiny_http::Server::http(("127.0.0.1", port)) {
            Ok(server) => {
                info!("remote API listening on http://127.0.0.1:{port}  (POST /cmd, GET /status)");
                std::thread::Builder::new().name("nd-remote-http".into()).spawn(move || serve(server, queue, port)).expect("spawn remote http thread");
            }
            Err(e) => {
                warn!("remote API could not bind 127.0.0.1:{port}: {e}; set ND_REMOTE_PORT or ND_REMOTE=0");
                return;
            }
        }
        app.insert_resource(inbox)
            .init_resource::<Held>()
            .init_resource::<EventLog>()
            .init_resource::<History>()
            .init_resource::<WindowRequests>()
            .add_systems(Update, remote_commands.run_if(requests).in_set(SimSet::Input).before(crate::tools::tool_input).before(crate::city_reset::on_city_replaced))
            .add_systems(Update, (log_events, record_history).in_set(SimSet::Sync))
            // Before the panel draws, so a request shows the same frame.
            .add_systems(bevy_egui::EguiPrimaryContextPass, window::apply_window_requests.before(crate::ui::side_panel));
    }
}
