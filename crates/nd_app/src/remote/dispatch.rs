//! The command registry and the dispatcher. `COMMANDS` is the one list of
//! commands: each has its name, its other names, what it may change, its
//! help (`help` is generated from here) and its handler. `remote_commands`
//! drains the queue once a frame; `execute` looks a command up, asks for
//! `confirm` before one that replaces the city, and runs it.

use std::collections::HashMap;
use std::sync::OnceLock;

use bevy::prelude::*;
use serde_json::{json, Value};

use super::ctx::Ctx;
use super::server::{Pending, Inbox, Reply};
use super::view::*;
use super::*;

/// A command's handler.
pub(super) type Handler = fn(&Value, &mut Ctx) -> Result<Value, String>;

/// What a command may change. Only `Replace` is acted on today (it asks
/// for `confirm`); the rest say what a read-only or restricted mode of
/// the API would have to refuse.
#[derive(Clone, Copy)]
pub(super) enum Effect {
    /// Reads only.
    Read,
    /// What the player sees, not the city: camera, windows, map layers,
    /// tools, the selection.
    View,
    /// Changes the city.
    Game,
    /// Writes files (saves, exports, screenshots, flags).
    Files,
    /// Dev and testing levers (money, contamination, staged incidents).
    Dev,
    /// May call the committee's model backend, which can cost money.
    Paid,
    /// May throw the running city away; the check says whether this call
    /// does, after validating what the command validates first.
    Replace(fn(&Value, &Ctx) -> Result<Replaces, String>),
}

/// Whether one call of a `Replace` command replaces the city.
pub(super) enum Replaces {
    /// It does not (e.g. `game_history` listing).
    No,
    /// It does: `confirm: true` is needed when the city has play time no
    /// save holds (`Sim::unsaved_play`).
    IfUnsaved,
    /// It does, and always needs `confirm: true`; the refusal says why.
    Always(String),
}

pub(super) struct Cmd {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub effect: Effect,
    pub run: Handler,
    /// Field name and what it means, as `help` lists them.
    pub help: &'static [(&'static str, &'static str)],
}

/// A command by its name or one of its aliases.
fn lookup(name: &str) -> Option<&'static Cmd> {
    static BY_NAME: OnceLock<HashMap<&'static str, &'static Cmd>> = OnceLock::new();
    BY_NAME
        .get_or_init(|| COMMANDS.iter().flat_map(|c| std::iter::once(c.name).chain(c.aliases.iter().copied()).map(move |n| (n, c))).collect())
        .get(name)
        .copied()
}

/// [r38-load] Requests waiting for a city to be in: a load reads the save on
/// a worker thread and a new city's first drawing takes many frames, so the
/// command that asked for it is answered only once the city is there, and
/// whatever else came meanwhile waits its turn, and its caller with it
/// (`Pending::hold`; commands that only read are answered at once).
#[derive(Resource, Default)]
pub(super) struct Held {
    queue: std::collections::VecDeque<Pending>,
    waiting: Option<Waiting>,
}

/// A command that replaced the city, with its answer (a load's is made when
/// the load ends).
struct Waiting {
    p: Pending,
    reply: Reply,
    load: bool,
}

/// Run condition for [`remote_commands`]: a request is waiting or held.
pub(super) fn requests(inbox: Res<Inbox>, held: Res<Held>) -> bool {
    super::server::inbox_waiting(inbox) || held.waiting.is_some() || !held.queue.is_empty()
}

/// A save is being read, or a new city drawn for the first time.
fn city_on_its_way(ctx: &Ctx) -> bool {
    ctx.saves.loading() || ctx.sim.full_rebuild || ctx.sim.held
}

/// The command only reads (or is unknown: it is refused at once).
fn reads(cmd: &Value) -> bool {
    cmd.get("cmd").and_then(Value::as_str).and_then(lookup).is_none_or(|c| matches!(c.effect, Effect::Read))
}

pub(super) fn remote_commands(inbox: Res<Inbox>, mut held: ResMut<Held>, mut ctx: Ctx) {
    // Take the batch out first: the lock must not be held while commands run.
    held.queue.extend(inbox.drain());
    if !city_on_its_way(&ctx) {
        if let Some(w) = held.waiting.take() {
            let reply = match ctx.saves.load_result.take().filter(|_| w.load) {
                Some(r) => shape(r.and_then(|m| files::loaded(m, &w.p.cmd, &mut ctx))),
                None => w.reply,
            };
            let _ = w.p.reply.send(reply);
        }
    }
    let mut next = 0;
    while next < held.queue.len() {
        if city_on_its_way(&ctx) && !reads(&held.queue[next].cmd) {
            held.queue[next].hold();
            next += 1;
            continue;
        }
        let Some(p) = held.queue.remove(next) else { break };
        if !p.take() {
            continue;
        }
        let before = (ctx.saves.loading(), ctx.sim.generation);
        let reply = run_one(&p.cmd, &mut ctx);
        let load = ctx.saves.loading() && !before.0;
        if load || ctx.sim.generation != before.1 {
            held.waiting = Some(Waiting { p, reply, load });
            continue;
        }
        // The HTTP side may have timed out and gone; nothing to do then.
        let _ = p.reply.send(reply);
    }
}

/// Run one command and shape its reply.
pub(super) fn run_one(cmd: &Value, ctx: &mut Ctx) -> Reply {
    let result = execute(cmd, ctx);
    // [fix/review-app] A command that replaced the city: reset what named
    // the old one's ids now, before the next command in this batch reads
    // it (`city_reset` would only run later this frame).
    {
        let Ctx { sim, epoch, tools, selection, eplan, follow, fly, overlays, lighting, .. } = ctx;
        crate::city_reset::catch_up(sim.generation, epoch, tools, selection, eplan, follow, fly, overlays, lighting);
    }
    shape(result)
}

fn shape(result: Result<Value, String>) -> Reply {
    match result {
        Ok(mut body) => {
            if body.get("ok").is_none() {
                body["ok"] = json!(true);
            }
            Reply { status: 200, body }
        }
        Err(e) => Reply { status: 400, body: json!({ "ok": false, "error": e }) },
    }
}

/// [r16-crash] How a reply to a command that panicked begins.
pub(super) const INTERNAL: &str = "internal error";

fn execute(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let name = cmd.get("cmd").and_then(Value::as_str).ok_or("missing \"cmd\" field; try {\"cmd\": \"help\"}")?;
    let c = lookup(name).ok_or_else(|| format!("unknown command {name:?}; try {{\"cmd\": \"help\"}}"))?;
    if let Effect::Replace(check) = c.effect {
        confirm_replace(cmd, ctx, c.name, check)?;
    }
    // [r7-sim-thread] A command that changed the city says on which tick
    // (between that tick and the next): a replay applies it there.
    let edits = ctx.sim.world.stats_edits();
    // [r16-crash] A panic in a command (a bad id it indexed with, a city it
    // did not expect) is that command's error, not a closed game: the
    // crash log has it, the caller gets a 400 saying so.
    let mut v = crate::crash::contain_logged(c.name, || (c.run)(cmd, ctx)).map_err(|m| format!("{INTERNAL} in {:?}: {m} (contained, the game carried on; details in saves/crash.log)", c.name))??;
    if ctx.sim.world.stats_edits() != edits {
        if let Some(o) = v.as_object_mut() {
            o.entry("edit_tick").or_insert(serde_json::json!(ctx.sim.world.clock.tick));
        }
    }
    Ok(v)
}

/// [fix/review-app] A command that throws the running city away asks for
/// `"confirm": true`, so an agent cannot wipe a player's game by accident:
/// `load`, `new_game` and `generate_city` when the city has play time no
/// save holds (a city just saved, just loaded, not yet run or untouched
/// needs none), `game_history {action: revert}` always. The command's own
/// argument checks come first.
fn confirm_replace(cmd: &Value, ctx: &Ctx, name: &str, check: fn(&Value, &Ctx) -> Result<Replaces, String>) -> Result<(), String> {
    let why = match check(cmd, ctx)? {
        Replaces::No => return Ok(()),
        Replaces::IfUnsaved if !ctx.sim.unsaved_play() => return Ok(()),
        Replaces::IfUnsaved => {
            let clock = &ctx.sim.world.clock;
            format!(
                "{name} replaces the running city (day {}, {}), which has play time no save holds; save it first, or send confirm: true to replace it anyway",
                clock.day() + 1,
                clock.format_hhmm()
            )
        }
        Replaces::Always(why) => why,
    };
    if opt_bool(cmd, "confirm")? == Some(true) {
        return Ok(());
    }
    Err(why)
}

/// [waterfront] `shore`, `beaches`, `jetties` and `waterfront_parcels`
/// share one handler, which goes by the name it was called by.
fn shore_command(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    shore::command(cmd.get("cmd").and_then(Value::as_str).unwrap_or(""), cmd, &mut ctx.sim.world)
}

use Effect::*;

pub(super) static COMMANDS: &[Cmd] = &[
    Cmd { name: "help", aliases: &[], effect: Read, run: |_, _| Ok(help::help()), help: &[] },
    Cmd { name: "containers", aliases: &["boxes"], effect: Read, run: containers::containers, help: &[
        ("note", "[K34] (no fields) the town's shipping containers: where they are, the counts since records began (arrived by rail/sea/road, delivered, sold to stack developers, bought off the lorry, sent out, sold, scrapped, steel made), the depots and the Stacks homes built of boxes"),
        ("box", "an id or a box number (\"KOLU 482913 7\"): its life story (as inspect {box})"),
        ("building", "id: the boxes it holds (a depot's stock, a home's walls)"),
    ] },
    Cmd { name: "status", aliases: &[], effect: Read, run: |_, ctx| Ok(status::status(ctx)), help: &[] },
    Cmd { name: "airports", aliases: &[], effect: Read, run: airports::airports, help: &[
        ("note", "[airport] (no fields) every airport's card: flights today and yesterday, passengers (visitors, business, residents away), cargo in and out, delays, cancellations, noise complaints, fees and upkeep, how passengers reach it, the transit serving the terminal, the planes on and over the field (phase, position, height) and the next arrivals; and the sizes on offer with their costs"),
    ] },
    Cmd { name: "frame_stats", aliases: &["frames"], effect: Read, run: |cmd, ctx| {
        let out = ctx.frame_stats.json();
        if cmd.get("reset").and_then(|v| v.as_bool()).unwrap_or(false) {
            ctx.frame_stats.reset();
        }
        Ok(out)
    }, help: &[
        ("note", "[r6-perf] the last ~2,000 frames: FPS, frame and sim ms (mean, p50, p95, p99, max), frames over 33/50/100 ms, ticks run"),
        ("reset", "bool: start a fresh window after this reply"),
    ] },
    Cmd { name: "memory", aliases: &[], effect: Read, run: |_, ctx| Ok(status::memory_json(ctx)), help: &[
        ("note", "[memory] the process working set, peak and commit charge (MB), the renderer's mesh/material/image and entity counts, and the world's big counts"),
    ] },
    Cmd { name: "audio", aliases: &["sound"], effect: View, run: audio::audio, help: &[
        ("get", "[sound] (or no fields) the sliders, mute, focus rule, sound card, bus gains, the beds' weights, levels and targets, what the camera hears, the spot sounds held (kind, gain, distance, pan) and candidates near, voices, audio-thread CPU %"),
        ("set", "{master, ambience, effects, ui, music: 0..1, muted: bool, unfocused: mute|duck|keep, spots: {transit, sirens, works, nightlife, horns, weather: 0..1}}: any of them; saved in settings.ron"),
        ("play", "a UI cue by name (click, tool_change, road_point, road_done, implement, building_placed, bulldoze, zone_paint, window_open, window_close, error, alert, speed_up, speed_down, pause, resume), rate limited"),
    ] },
    Cmd { name: "audio_capture", aliases: &[], effect: Files, run: audio::capture, help: &[
        ("path", "[sound] optional .wav (see files); default exports/wav/capture-<unix ms>.wav: what the camera hears now, rendered offline by the same engine"),
        ("seconds", "0.5..60, default 6"),
        ("as_set", "true: at the player's sliders (default: the default sliders, so captures compare)"),
        ("spots", "false: the beds alone (default: with the spot sounds held now)"),
    ] },
    Cmd { name: "pause", aliases: &[], effect: Game, run: time::pause, help: &[
        ("paused", "bool, omitted toggles"),
    ] },
    Cmd { name: "speed", aliases: &[], effect: Game, run: time::speed, help: &[
        ("index", "0..5"),
        ("value", "multiple of real time for what moves (1 = people walk at their true pace; the clock runs 15x faster than that), snapped to the nearest step"),
    ] },
    Cmd { name: "step", aliases: &[], effect: Game, run: time::step, help: &[
        ("ticks", "advance n sim minutes now, even while paused (default 1, max 100000); the committee's round runs each new day, and a meeting it calls stops the step there (reply `stopped`)"),
    ] },
    Cmd { name: "run_to", aliases: &[], effect: Game, run: time::run_to, help: &[
        ("tick", "[r7-sim-thread] run on (unpaused, on the sim thread) and pause exactly when the clock reaches this tick"),
        ("ticks", "or this many ticks from now"),
        ("speed_index", "optional speed to run at (0..5)"),
    ] },
    Cmd { name: "fingerprint", aliases: &[], effect: Read, run: time::fingerprint, help: &[
        ("note", "[r7-sim-thread] a hash of the whole world (as perf_probe ND_FINGERPRINT): same hash, same city"),
    ] },
    Cmd { name: "seed_demo", aliases: &[], effect: Game, run: city::seed_demo, help: &[] },
    Cmd { name: "save", aliases: &[], effect: Files, run: files::save, help: &[
        ("name", "optional: save as a named game, saves/<name>.ron (file-safe) with a sidecar <name>.meta.json and a map picture <name>.png"),
        ("path", "optional; neither: writes saves/city.ron and a dated slot (with a picture)"),
    ] },
    Cmd { name: "quit", aliases: &[], effect: Files, run: files::quit, help: &[
        ("save", "bool: quick save first (saves/city.ron and a dated slot), then quit"),
        ("force", "bool: quit even with unsaved work, without saving"),
        ("returns", "quitting (true: the game exits after this reply and any save still being written), or asked (true: unsaved work, so the game shows its question: Save and quit / Quit without saving / Cancel)"),
    ] },
    Cmd { name: "game_menu", aliases: &[], effect: View, run: files::game_menu, help: &[
        ("open", "bool, omitted toggles: the Esc menu (Resume, Save, Load, Title, Settings, Quit)"),
        ("returns", "open, quit_prompt (the question before quitting is up), unsaved_work"),
    ] },
    Cmd { name: "city_name", aliases: &["city_identity"], effect: Game, run: identity::city_name, help: &[
        ("name", "optional: rename the city (tidied, at most 40 characters; empty leaves it unnamed)"),
        ("returns", "name, display_name, game_id (null for a legacy save until it is next saved), history_entries"),
    ] },
    Cmd { name: "game_history", aliases: &[], effect: Replace(identity::replaces), run: identity::game_history, help: &[
        ("action", "list (default)|bookmark|unmark|mark|revert"),
        ("game_id", "list: another game's history"),
        ("marked_only", "list: bool"),
        ("path", "bookmark/unmark/revert: an entry's path from list (or file: its file name)"),
        ("label", "bookmark/mark: the moment's name"),
        ("confirm", "revert: must be true (the running city is replaced, as Load)"),
        ("returns", "entries newest first: path, file, day, population, treasury, buildings, saved_unix, city, bookmark, thumbnail"),
    ] },
    Cmd { name: "load", aliases: &[], effect: Replace(files::load_replaces), run: files::load, help: &[
        ("path", "a .ron save (see files)"),
        ("confirm", "true to replace a city with play time no save holds (refused without it)"),
    ] },
    Cmd { name: "new_game", aliases: &[], effect: Replace(city::new_game_replaces), run: city::new_game, help: &[
        ("preset", "river_valley|islands|coast|delta|plains|flat (default river_valley)"),
        ("seed", "u64"),
        ("water", "0..1"),
        ("relief", "0..1 height variation"),
        ("branching", "0..1"),
        ("islands", "0..8"),
        ("climate", "temperate|desert|tropical|arctic|volcanic (default desert; iceland = volcanic)"),
        ("highway", "ignored: every new game has the highway and the trunk line"),
        ("site", "[r25-site] a real-place site file (sites/<name>.hfsite under the game's folder, made by tools/world_import): the ground and water come from it, the preset and levers are ignored"),
        ("offset", "with site: [east, north] metres from the site's centre to the middle of the 3.6 km starting map (default [0, 0]; snapped to 10 m)"),
        ("vertical_scale", "with site: heights times this (default 1)"),
        ("confirm", "true to replace a city with play time no save holds (refused without it)"),
        ("city_story", "[r25-stories] the city's story: a story key (see stories), random or none (default none): the whole city builds in it outside painted districts"),
        ("note", "throws the city away; omitted levers take the preset's"),
    ] },
    Cmd { name: "generate_city", aliases: &[], effect: Replace(city::generate_city_replaces), run: city::generate_city, help: &[
        ("preset", "grid_plaza|coastal_river|old_town|twin_centres|perfect_city (default grid_plaza)"),
        ("seed", "u64 (default 1; perfect_city 5): the city and its landscape"),
        ("landscape", "optional landscape preset to lay it on instead of the city preset's own (river_valley|islands|coast|delta|plains|flat)"),
        ("water", "0..1"),
        ("relief", "0..1"),
        ("branching", "0..1"),
        ("climate", "temperate|desert|tropical|arctic|volcanic (default: the city preset's, desert)"),
        ("confirm", "true to replace a city with play time no save holds (refused without it)"),
        ("city_story", "[r25-stories] the city's story: a story key, random or none (default none); the reply has city_story"),
        ("note", "throws the city away: a new game with a whole generated city (tensor-field streets, zoning, highway interchanges, a coal plant); returns the landscape summary and city {arterial, collector, local, zones, lots, interchanges, way_in, centres}"),
    ] },
    Cmd { name: "terrain_at", aliases: &[], effect: Read, run: |cmd, ctx| Ok(land::terrain_at(&ctx.sim.world, req_point(cmd)?)), help: &[
        ("x", "f"),
        ("y", "f"),
        ("returns", "natural/ground/surface heights, slope, water (kind, current, width), nearest shore, hot spot, power sites and dock placement for the lot there, survey (every land layer's value 0..1 there: resources, and the chance of each industry kind)"),
    ] },
    Cmd { name: "remediate", aliases: &[], effect: Game, run: city::remediate, help: &[
        ("x", "f"),
        ("y", "f"),
        ("radius", "m, default 100, at most 300"),
        ("note", "pay to dig out the contamination there at once (450 per cell of full contamination)"),
    ] },
    Cmd { name: "cleanup", aliases: &["clean_up"], effect: Game, run: city::cleanup, help: &[
        ("x", "f"),
        ("y", "f"),
        ("radius", "m, default 100, at most 300"),
        ("quote", "bool: only price it"),
        ("note", "the Bulldoze tool's Clean up ground: paid up front (450 per cell of full contamination), a crew digs it out from the middle over 2-6 days; returns the quote and the crews at work. tool {tool: bulldoze, kind: cleanup, radius, hover: [x, y]} shows the preview"),
    ] },
    Cmd { name: "contaminate", aliases: &[], effect: Dev, run: dev::contaminate, help: &[
        ("x", "f"),
        ("y", "f"),
        ("radius", "m, default 60"),
        ("amount", "0..1, default 0.6"),
        ("note", "testing: pour contamination onto the ground"),
    ] },
    Cmd { name: "paint_mural", aliases: &[], effect: Dev, run: dev::paint_mural, help: &[
        ("building", "id"),
        ("group", "crew id (default: the first street-art crew)"),
        ("quality", "-1..1, default 0.6"),
        ("seed", "u64"),
        ("note", "testing: a mural on that building's street face now"),
    ] },
    Cmd { name: "dirt_at", aliases: &["contamination_at"], effect: Read, run: city::dirt_at, help: &[
        ("x", "f"),
        ("y", "f"),
        ("returns", "contamination, dirty_nearby {plants [{building, name, what, distance_m, level, reach_m}], home_exposure, farm_exposure}"),
    ] },
    Cmd { name: "resource", aliases: &[], effect: Read, run: city::resource, help: &[
        ("x", "f"),
        ("y", "f (or z)"),
        ("returns", "wind (site_factor, mean_ms, now_ms, typical_yield, yield_now, cut_out_now) and solar (site_factor, climate_sun, sun, yield_now) at the point, and the climate"),
    ] },
    Cmd { name: "grid", aliases: &[], effect: Read, run: |_, ctx| Ok(land::grid_json(&ctx.sim.world)), help: &[
        ("returns", "time-of-use import/export price now, demand now vs the full draw, weather, day_ahead (24 h: hour, temp_c, demand_mw, import_price, export_price if the weather holds), last_24h (recorded demand, supply, imports, exports, price, temperature)"),
    ] },
    Cmd { name: "weather", aliases: &[], effect: Read, run: |_, ctx| Ok(land::weather_json(&ctx.sim.world)), help: &[
        ("returns", "label, cloud, wind (0..1), wind_ms, temp_c, spell (normal|heat wave|cold snap|storm), spell_hours_left, climate, turbine cut-in/rated/cut-out m/s, fog (the weather's: kind mist|fog, visibility_m, depth_m; null when clear)"),
    ] },
    Cmd { name: "site_info", aliases: &[], effect: Read, run: |cmd, _| land::site_info(cmd), help: &[
        ("site", "a site file in sites/ (.hfsite)"),
        ("offset", "[east, north] of the 3.6 km start square's centre, metres from the site's centre (default [0, 0])"),
        ("returns", "[r25-site] what New Game, Real place shows: label (coordinates), size_m, koppen, game_climate, land_share, tree_cover, cover, lakes and rivers kept and dropped, room_m, rings, climate lines, credits (line: shown verbatim), start {ok, dry_share, dry_centre, sides_by_land, sea, problems, warnings} and best_start (the nearest offset that passes)"),
    ] },
    Cmd { name: "landscape", aliases: &[], effect: Read, run: |_, ctx| Ok(land::summary(&ctx.sim.world)), help: &[
        ("returns", "preset and levers, rivers (width, current, hydro_ok), lakes, sea, hot spots, highway ends and through cars, bridges, docks, ships"),
    ] },
    Cmd { name: "tiles", aliases: &["land_tiles"], effect: Read, run: |_, ctx| Ok(tiles::list(&ctx.sim.world)), help: &[
        ("returns", "[r4-tiles] the land round the starting map in tiles of 1.2 km (tile [i, j] centred on [i, j] * 1200; the start map is i, j in -1..1): tile_m, max_half_m, bought, treasury, and per tile: owned, buyable (next to the city's land), price, bounds, land / sea / river / lake / level / buildable shares, height low-mean-high, slope, fertility, oil, rock, hot_spots, river_crosses, highway, rail, roads, summary"),
    ] },
    Cmd { name: "buy_tile", aliases: &[], effect: Game, run: tiles::buy, help: &[
        ("tile", "[i, j] the tile (or pos: [x, y], a point in it)"),
        ("dry_run", "bool: only the price, or why it cannot be bought"),
        ("returns", "[r4-tiles] paid, treasury, land_half_m, bought; refused with the reason (not next to the city's land, past the outer ring, already owned, the treasury short)"),
    ] },
    Cmd { name: "pick_tile", aliases: &[], effect: View, run: tiles::pick, help: &[
        ("tile", "[i, j], or null: the tile picked in the Land for sale window (turns the layer on)"),
    ] },
    Cmd { name: "ships", aliases: &[], effect: Read, run: |_, ctx| Ok(economy::ships(&ctx.sim.world)), help: &[
        ("returns", "every ship and boat: freighters, ferries, marina boats and (fishing) trawlers with name, port, at, heading_deg, state (in_port|outbound|fishing|hauling|returning|unloading), at_sea, nets_out, fish_aboard, catch_today; count, trawlers_at_sea"),
    ] },
    Cmd { name: "set_weather", aliases: &[], effect: Dev, run: dev::set_weather, help: &[
        ("cloud", "0..1 (rain or snow above 0.6, by climate)"),
        ("wind", "0.05..1"),
        ("temp_c", "-50..55"),
        ("spell", "normal|storm|heat_wave|cold_snap (optional); a cloud of 0.45 or less with no spell ends a storm"),
        ("fog", "[r22-sky] auto|none|mist|fog: force the drawn fog layer for this run (auto follows the weather; render only)"),
        ("note", "dev: sets the sky now; it drifts again hour by hour"),
    ] },
    Cmd { name: "build_now", aliases: &[], effect: Dev, run: dev::build_now, help: &[
        ("x", ""),
        ("y", ""),
        ("radius", "m, default 60"),
        ("note", "dev: [r5-hillside] every empty zoned lot whose centre is in the circle gets its building now, finished (test scenes)"),
    ] },
    Cmd { name: "rush_site", aliases: &[], effect: Game, run: dev::rush_site, help: &[
        ("building", "one of the city's own buildings still under construction"),
        ("note", "[r19-civic] open it now for a quarter of its price still to build, paid from the treasury. Reply `paid`, `treasury`"),
    ] },
    Cmd { name: "open_city_sites", aliases: &[], effect: Dev, run: dev::open_city_sites, help: &[
        ("note", "dev: [r19-civic] every city building still under construction opens now, free (test scenes). Reply `opened`"),
    ] },
    Cmd { name: "grant", aliases: &[], effect: Dev, run: dev::grant, help: &[
        ("amount", "money added to the treasury (dev), default 100000"),
    ] },
    Cmd { name: "walk_to", aliases: &[], effect: Dev, run: dev::walk_to, help: &[
        ("citizen", "id"),
        ("to", "[x,y]"),
        ("from", "[x,y] (default: where they are)"),
        ("note", "dev: sends the citizen out on foot by the walk graph (footbridges included)"),
    ] },
    Cmd { name: "list_saves", aliases: &[], effect: Read, run: |_, _| Ok(files::list_saves()), help: &[
        ("note", "newest first: path, name, kind (named|latest|autosave|dated), modified_unix, bytes, day, population, treasury, buildings, landscape (null for saves without a sidecar), thumbnail (absolute path of the PNG, or null), city (\"Unnamed city\" when none), game_id; by_city groups the paths by city name"),
    ] },
    Cmd { name: "plan", aliases: &[], effect: Read, run: |_, ctx| Ok(planning::plan(ctx)), help: &[] },
    Cmd { name: "add_road", aliases: &[], effect: Game, run: planning::add_road, help: &[
        ("points", "[[x,y] or [x,y,level],...] (2+; level metres above ground, negative below)"),
        ("elevation", "level for points without one (number), or a list"),
        ("tunnel", "bool: default level -8 m"),
        ("lanes_fwd", "0..4 (streets)"),
        ("lanes_bwd", "0..4"),
        ("kind", "street|path|rail"),
        ("tracks", "rail: 2 (default, double track, one each way) or 1 (single track)"),
        ("use", "mixed|car_only (streets): stored on the road; omitted, the use follows the lanes as before (a one-way street of 3+ lanes is a highway)"),
        ("curved", "bool"),
        ("hard_corners", "bool, default false: a straight street's sharp bends are rounded as the Road tool rounds them (points snapped onto a road kept); true keeps them as given"),
        ("snap", "bool, default true (a path end also snaps onto a park gate)"),
        ("from_junction", "path only: start on this grounds_junctions index"),
        ("to_junction", "path only: end on this index"),
        ("implement", "bool, default false (pending in the project)"),
        ("bridge", "[r42-bridges] the bridge it crosses water on: girder|box_girder|truss|deck_arch|tied_arch|cable_stayed|cable_stayed_two|suspension. Needed when it crosses water (refused without, saying what fits and the prices)"),
        ("check", "[r42-bridges] bool: only say what it would cost, where it crosses water and which bridges fit (cost, crossings, bridges, refused); nothing is added"),
        ("over_highway", "path only, bool, default true: a path at grade across a highway goes over it on a deck with ramps [r18-bikes]; a path at the tunnel level keeps its ends at grade (portals)"),
        ("returns", "gesture_id, joined (path ends on a grounds gate), path_level (what was done to a path's levels, or null), project state; switchback (points of a way up the hill for legs too steep, to send as points) and hill_route (its numbers, or {why}) [r19-hills]"),
    ] },
    Cmd { name: "bridge", aliases: &[], effect: Game, run: planning::bridge, help: &[
        ("gesture", "a road, railway or path of the plan (its gesture id)"),
        ("kind", "[r42-bridges] pick its bridge: girder|box_girder|truss|deck_arch|tied_arch|cable_stayed|cable_stayed_two|suspension; omitted: only say what fits. A bridge already built keeps its kind"),
        ("returns", "gesture, picked, crossings [{at, length, depth}], bridges [{kind, label, fits, price, clear_span, clearance, ships | why}], built [{kind, at, length, clearance}]"),
    ] },
    Cmd { name: "hill_route", aliases: &[], effect: Read, run: planning::hill_route, help: &[
        ("from", "[x,y]: where the road starts (or points)"),
        ("to", "[x,y]: where it ends"),
        ("points", "[[x,y] or [x,y,level],...]: a road of more legs instead (legs at grade too steep are each given a way up)"),
        ("kind", "street|path (default street)"),
        ("lanes_fwd", "0..4 (streets, default 1)"),
        ("lanes_bwd", "0..4 (default 1)"),
        ("returns", "[r19-hills] needed, route {points, levels, length, rise, steepest, grade, hairpins, earthwork, buildings, summary} or {why} when no way fits, tunnel {points, levels} or null, grade_warnings, refused, search_ms; read only"),
    ] },
    Cmd { name: "road_use", aliases: &["set_road", "road_edit"], effect: Game, run: planning::road_use, help: &[
        ("gesture", "the road's gesture id"),
        ("use", "pedestrian|mixed|car_only: what the road carries (the lanes stay); mixed: pavements, street speed, lots along it; car_only: no walkers, highway speed, fronts nothing"),
        ("lanes_fwd", "0..4 (the use stays)"),
        ("lanes_bwd", "0..4"),
        ("implement", "bool, default false (pending in the project)"),
        ("returns", "gesture, use, was, lanes_fwd, lanes_bwd, implement_refused"),
    ] },
    Cmd { name: "walk_crossings", aliases: &["crossing_use"], effect: Read, run: super::walk_survey::walk_crossings, help: &[
        ("at", "[x,y] (default: the whole town)"),
        ("radius", "metres round `at`, default 80"),
        ("all", "bool: also list jaywalking edges nobody used"),
        ("reset", "bool: start the counts afresh"),
        ("note", "[walk-crossings] every crossing (kind, marked, closed, bridged, button) and its use since the walk graph was built: walkers at grade, of them against the light or mid-block, walkers and cyclists over its footbridge, walkers who planned again on finding it shut"),
    ] },
    Cmd { name: "connectivity", aliases: &["stranded", "no_route"], effect: Read, run: super::connectivity::connectivity, help: &[
        ("segments", "bool: also list the streets and paths cut off from the main networks (the connectivity layer's data)"),
        ("all", "with segments: every street and path, connected or not"),
        ("returns", "islands (as `islands`), stranded [{net walk|road, center, lots, buildings, residents, workers, here_now, text}], alerts [{seq, kind no_route|stranded_walk|stranded_road, pos, building, count, text}], failed_trips, failed_today, walk_main, drive_main"),
    ] },
    Cmd { name: "walk_networks", aliases: &["walknets", "pedestrian_networks"], effect: Read, run: super::connectivity::walk_networks, help: &[
        ("buildings", "how many building names to list per network (default 8)"),
        ("returns", "layer (the map layer key, for `overlay`), count, networks [{id (kept across rebuilds; a merge keeps the larger one's), main, name, color (#hex), color_linear, nodes, edges, underground_edges, buildings, residents, workers, lo, hi, center, some_buildings}], main first then by buildings and edges"),
    ] },
    Cmd { name: "islands", aliases: &["ferry_islands"], effect: Read, run: super::connectivity::islands, help: &[
        ("returns", "islands [{name, center, car_ferry, terminals, mainland, buildings, residents, workers, sail_minutes, wait_minutes_now, police, fire, health, loads_waiting}] (walk networks off the main one that ferries join to it), crossings [{a, b, metres, car_ferry}], today {residents_carried, ferry_riders, loads_ferried, lorries_ferried, missed_last_boat, moved_to_mainland, island_jobs_given_up}, now {on_the_piers, aboard, loads_at_piers}"),
    ] },
    Cmd { name: "grounds_junctions", aliases: &["park_junctions"], effect: Read, run: planning::grounds_junctions, help: &[
        ("lot", "optional lot id"),
        ("kind", "park|plaza|stadium|campus|station|beach"),
        ("near", "[x,y]"),
        ("radius", "m around near (default 150)"),
        ("returns", "junctions [{index, pos, kind, lot, attached, walk_node, gesture_id}] (the Path tool's snap rings) and links (paths joined to grounds)"),
    ] },
    Cmd { name: "add_roundabout", aliases: &[], effect: Game, run: planning::add_roundabout, help: &[
        ("level", "metres above the ground (negative below; -5 or lower is a tunnel), default 0: roads drawn to it at its level join it, the rest pass under or over"),
        ("center", "[x,y] (snaps onto a junction within 12 m or a street within 6 m)"),
        ("radius", "m to the ring centreline, 12..120 (or diameter 24..240)"),
        ("lanes", "1|2|3 ring lanes"),
        ("implement", "bool"),
        ("returns", "gesture_id, roundabout {joins, cuts_roads, takes_buildings}, project state"),
    ] },
    Cmd { name: "widen_roundabout", aliases: &["widen_ring"], effect: Game, run: planning::widen_roundabout, help: &[
        ("at", "[x,y] near the roundabout's centre (within 30 m; or `center`)"),
        ("radius", "picks among rings nested round one centre (default the smallest)"),
        ("lanes", "1|2|3 ring lanes (default one more)"),
        ("implement", "bool, default false (pending in the project)"),
        ("note", "[r17-roundabouts] the outer edge stays: the new lane comes out of the island, so nothing around the ring is taken"),
        ("returns", "gesture_id, implemented, roundabout {center, radius, lanes, was {radius, lanes}, takes_buildings}, project state"),
    ] },
    Cmd { name: "add_interchange", aliases: &["interchange"], effect: Game, run: planning::add_interchange, help: &[
        ("from", "[x,y]: one end of the cross street, on one side of the highway"),
        ("to", "[x,y]: the other end, across the highway"),
        ("lanes_fwd", "cross street lanes (default 2)"),
        ("lanes_bwd", "(default 2)"),
        ("check", "bool: only plan it, add nothing"),
        ("layout", "street_under (default: the diamond, the highway lifted over the street) or street_over (the street on a bridge over the highway, the ramps climbing to it)"),
        ("implement", "bool"),
        ("returns", "gesture_ids, interchange {kept_street, terminals, crossings, roads [{points, lanes}]}, or refused {why, at}; project state"),
    ] },
    Cmd { name: "add_zone", aliases: &[], effect: Game, run: planning::add_zone, help: &[
        ("polygon", "[[x,y],...] (3+)"),
        ("land_use", "residential|commercial|industrial|civic|park, or leisure (commercial with the leisure sub-zone; entertainment is an alias)"),
        ("sub_zone", "commercial only: auto|neighbourhood|retail|offices|leisure"),
        ("implement", "bool"),
    ] },
    Cmd { name: "paint", aliases: &[], effect: Game, run: planning::paint, help: &[
        ("land_use", "residential|...|park, beach (a public beach: a park on parcels that run down to the water), nature (a nature park: the ground left as it lies, trails and woodland), national_park ([r34-wild] a National Park: a protected nature park with lookouts, cabins, a visitor centre and rangers), or none to unzone"),
        ("at", "[x,y] brush centre"),
        ("radius", "m (default the tool's)"),
        ("industry", "industrial only: auto|farming|oil|refinery|manufacturing|logistics|fishing|tech|mining|smelting|factory_farming, the sub-zone set on implement"),
        ("sub_zone", "commercial only: auto (the city picks per lot) | neighbourhood | retail | offices | leisure (the old entertainment zone; land_use leisure or entertainment does the same)"),
        ("rect", "[[x0,y0],[x1,y1]] marquee"),
        ("polygon", "[[x,y],...]"),
        ("implement", "bool"),
        ("note", "zones pre-cut parcels: brush = parcels the circle touches, rect/polygon = parcels whose centre is inside; parcels that refuse the use are listed with why; one call is one undo step"),
    ] },
    Cmd { name: "bulldoze", aliases: &[], effect: Game, run: planning::bulldoze, help: &[
        ("gesture_id", "int: the whole gesture"),
        ("at", "[x,y]: as a Bulldoze click there, the road's piece between its junctions (the rest stays); reply piece {gesture_id, from_m, to_m, roads_left}"),
        ("implement", "bool"),
        ("building", "or a city building's id: it goes at once, its ground back to the zoning plan"),
    ] },
    Cmd { name: "project", aliases: &[], effect: Game, run: planning::project, help: &[
        ("action", "list|new|switch|rename|delete|park|start|implement|undo|redo|discard"),
        ("id", "project id (default: the active one)"),
        ("name", "for new/rename, or to pick a project by name"),
        ("ask", "implement only: true asks first, as the game's Implement button does, when buildings would come down (reply did: false and confirm_needed; the same call again goes ahead)"),
        ("note", "several named projects; the active one is edited, the rest previewed dim; implement builds one at a time, the later one wins where two change the same gesture or parcel (warnings in the reply)"),
    ] },
    Cmd { name: "place", aliases: &[], effect: Game, run: place::place, help: &[
        ("kind", "toll_booth|toll_plaza (on a road: across the carriageway)|station|freight_yard|depot|parking|coal|solar|wind|nuclear|hydro|tidal|geothermal|shipping_port|ferry_terminal|police|fire|hospital|clinic|school|dispatch|monument|stadium|jail|trash_depot (services: tier or kind:tier)"),
        ("tier", "low|mid|high"),
        ("x", "f"),
        ("y", "f"),
        ("note", "hydro beside a river or stream with a current >= 0.8 m/s, tidal on the sea shore, geothermal over a hot spot; docks at the water's edge (they build a pier and a street stub); [airport] airfield|airport fitted to the ground at x,y (every heading tried unless heading: degrees of the runways from +x), check: true only says whether and how it fits"),
        ("heading", "airfield|airport: degrees of the runways from +x (default: the best fit)"),
    ] },
    Cmd { name: "plant_preview", aliases: &[], effect: Read, run: place::plant_preview, help: &[
        ("kind", "solar|wind|coal|..."),
        ("x", "f"),
        ("y", "f"),
        ("note", "read-only: MW, cost and upkeep on the site a click there takes (a lot, or unzoned ground joined into one), the Sunfield / Wind Park it would join and what it adds, and any problem"),
    ] },
    Cmd { name: "taxes", aliases: &["tax"], effect: Game, run: |cmd, ctx| taxes::command(cmd, &mut ctx.sim.world), help: &[
        ("set", "{line: rate, ...} where line is a key (residential_low|residential_mid|residential_high|grocery|bakery|gadget_shop|parking|nightlife_low|nightlife_mid|nightlife_high|farming|oil|refinery|manufacturing|logistics|fishing|tech) or a land use for its whole group; rate 0.2 or 20 (= 20%)"),
        ("category", "one line (with rate)"),
        ("import_duty", "share of import prices (0..1)"),
        ("reset", "bool: back to the standard rates"),
        ("returns", "every line: rate, default, pull, buildings, homes/jobs, today, yesterday, recent_per_day; by_land_use; duty"),
    ] },
    Cmd { name: "ledger", aliases: &["money", "books"], effect: Game, run: |cmd, ctx| ledger::command(cmd, &mut ctx.sim.world), help: &[
        ("account", "one account: \"treasury\" | \"outside\" | \"landlords\" | \"airline\" | \"household ID\" | \"person ID\" | \"business ID\" | \"owner ID\" | \"tourist ID\" | \"tower N\" (IDs as idx:version): balance and its last moves (and the full trace when it is traced)"),
        ("kind", "one kind of flow (rent, shop_rent, wages_and_pensions, payroll, income_tax, property_tax, ...): today and each kept day, by payer and payee class"),
        ("day", "one closed day (game day, from 1): totals by kind and every flow"),
        ("flows", "true: where rent, wages, profits, taxes and trade went today and yesterday (the money-flow page)"),
        ("trace", "an account to trace in full, or null to stop (dev)"),
        ("check", "bool: reconcile every account after every tick and report drifts (dev; slow in a big city)"),
        ("returns", "no field: balanced (the sum of every balance and the outside world is zero), accounts, untracked money and drifts, today's and yesterday's totals by kind (total, from_outside, to_outside)"),
    ] },
    Cmd { name: "tolls", aliases: &["toll"], effect: Game, run: |cmd, ctx| taxes::tolls(cmd, &mut ctx.sim.world), help: &[
        ("action", "list (default) | price | remove | inspect"),
        ("id", "booth id (or at: [x,y])"),
        ("price", "toll per car (lorries pay double)"),
        ("returns", "booths with cars and revenue today/yesterday/total, paid/free today, upkeep"),
    ] },
    Cmd { name: "incident", aliases: &[], effect: Dev, run: incidents::incident, help: &[
        ("kind", "fire|crime|medical|crash|takeover|chase"),
        ("building", "id (fire, crime; medical without citizen)"),
        ("intensity", "fire, dev: start it this big (0..1; one engine knocks off 0.012 a minute)"),
        ("citizen", "id (medical)"),
        ("car", "id (crash; default the car nearest at)"),
        ("at", "[x,y] (crash, takeover: the junction nearest)"),
        ("speed", "m/s (crash, default 25 = written off)"),
    ] },
    Cmd { name: "incidents", aliases: &[], effect: Read, run: incidents::incidents, help: &[
        ("active", "bool (only those under way)"),
        ("limit", "default 50, newest first"),
        ("kind", "fire|crime|medical|crash"),
    ] },
    Cmd { name: "units", aliases: &[], effect: Read, run: |cmd, ctx| Ok(units::units_list(&ctx.sim.world, opt_str(cmd, "kind")?, opt_bool(cmd, "out")?.unwrap_or(false), ctx.sim.frac())), help: &[
        ("kind", "optional: fire_engine|police_car|ambulance (or Engine|Car|Medic)"),
        ("out", "bool: only units out of the station"),
        ("returns", "units: unit id, title, kind, state, doing, pos, incident; select {unit} / inspect {unit} take the id"),
    ] },
    Cmd { name: "society", aliases: &[], effect: Game, run: |cmd, ctx| society::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "report (default)|evict|offend|tow_rv|abandon_rv|trash"),
        ("rv", "id (tow_rv: a camper or van of rv_list, towed within three hours, who lived in it moves to a camp; abandon_rv: its household walks away and it stands abandoned until the contractor tows it)"),
        ("building", "id (evict: its households go on the street; offend: the target; trash: one building's bins)"),
        ("citizen", "id (offend)"),
        ("kind", "theft|burglary|assault|murder|vandalism (offend, with building)"),
        ("kg", "trash to add, default 100"),
    ] },
    Cmd { name: "under_decks", aliases: &["undercroft", "bays"], effect: Game, run: |cmd, ctx| undercroft::command(cmd, &mut ctx.sim.world), help: &[
        ("near", "optional [x, y]: only bays within r of it"),
        ("r", "metres, with near (default 300)"),
        ("action", "optional: set (give a bay a use, with bay and use)"),
        ("bay", "id (set)"),
        ("use", "bare|market|hawkers|workshop|court (set)"),
        ("returns", "bays, by_use, visits/takings totals and yesterday, camps_under_decks, list (id, use, label, pos, len_m, width_m, headroom_m, under, walkway, park, open, since_day, holders, people_here, on_the_way, visits_today/yesterday, takings_today/yesterday, visits_total)"),
    ] },
    Cmd { name: "food_trucks", aliases: &["trucks", "street_vendors"], effect: Game, run: |cmd, ctx| food_trucks::command(cmd, &mut ctx.sim.world), help: &[
        ("found", "optional dev lever: a type (ice_cream|taco|noodle|kebab|coffee|hot_dog|fruit) or a count: start that many trucks now (deposit paid by the household best placed)"),
        ("household", "optional id, with a type in found: the household that runs it"),
        ("plan", "optional bool: plan the rest of today again from the next hour"),
        ("enabled", "optional bool (dev): false stops trucks starting up and anyone buying from one (to compare a town without them)"),
        ("spots", "optional bool, default true: include the crowd spots of the last plan"),
        ("returns", "[r14-foodtrucks] summary (trucks, by_type, open_now, on_road, at_home, customers_queuing, meals/takings today and yesterday, fed_hungry, open_by_hour[24], meals_by_spot, ice_cream_too_cold, founded/sold totals, the town's hungry); list (id, name, type, label, menu, price, household and its money, base, crew, place home|parked|open|road, doing, pos, pitch {segment, side, slot, legal_kerb}, car, queue, stock, meals/takings/costs today and yesterday, bought_local/wholesale_today, fed_hungry_today, losing_days, plan [{from, to, spot, kind, at, crowd, state}], visits_today/yesterday [{spot, kind, opened, closed, meals, takings}], model); crowd_spots (kind park|beach|stadium|nightlife|offices|event, name, at, crowd, from, to). inspect {food_truck: id} gives one truck"),
    ] },
    Cmd { name: "boats", aliases: &["private_boats"], effect: Read, run: boats::command, help: &[
        ("list", "optional bool, default true: every boat"),
        ("out", "optional bool: only the boats out on a trip"),
        ("limit", "optional, default 500"),
        ("returns", "[r18-water] boats, at_marinas, at_home_docks, by_kind, out_now, most_out_today, trips_today/yesterday, chance_per_round_now, places (purpose lunch|swim|visit, name, at); list (as inspect {boat}: id, name, kind, title, doing, owner {household, name}, kept {at, name, mooring marina|home_dock, berth, text}, at, speed_knots, heading_deg, heading, out, trip {purpose, to, place, leg out|there|back, started, turns_home_by, length_m, along_m, stay_min_left, end}, trips_total). select/follow/camera follow {boat: id} too"),
    ] },
    Cmd { name: "social", aliases: &[], effect: Read, run: |cmd, ctx| social::command(cmd, &ctx.sim.world), help: &[
        ("days", "daily history to include (default 7)"),
        ("talks", "latest conversations to list (default 10)"),
        ("group", "optional group id: that group in full, with its members"),
        ("note", "people talking: today's and yesterday's conversations, friendships, feuds, fights, meet-ups, jobs and flats through friends, couples moving in; pairs by bond city-wide; every crew and club with momentum, reputation, base and works (gigs, matches, readings, murals, gardens, businesses, petitions, protests); petitions to the player; murals, gardens, gigs; news. inspect {citizen} has a social block (ties with bond and how they met, groups, recent conversations)"),
    ] },
    Cmd { name: "street_events", aliases: &["nights"], effect: Read, run: |cmd, ctx| nights::command(cmd, &ctx.sim.world), help: &[
        ("limit", "rows of history and news (default 10)"),
        ("fresh", "bool: weigh the warehouses for a rave now (else the last 22:00 roll's)"),
        ("returns", "race (stage, meet, finish, route_m, racers with place and speed, crowd, incident, arrests, fines), race_planned, race_crew, rave (place, door, guests, queue, queue_at_door, inside, peak, complaints, incident, pull), rave_planned, rave_spots (warehouses with youth, artists, art_scene, neighbours, culture, has_scene, night_chance, why), history, news, totals"),
    ] },
    Cmd { name: "race", aliases: &[], effect: Game, run: |cmd, ctx| nights::race(cmd, &mut ctx.sim.world), help: &[
        ("at", "[x,y] optional: meet at the empty lot or surface car park nearest it"),
        ("returns", "race id and detail; errors if fewer than two locals with a fast car are free, or no lot pair 0.9-2.4 km apart"),
    ] },
    Cmd { name: "rave", aliases: &[], effect: Game, run: |cmd, ctx| nights::rave(cmd, &mut ctx.sim.world), help: &[
        ("building", "id optional: the warehouse"),
        ("at", "[x,y] optional: the old warehouse nearest it"),
        ("returns", "rave id and detail (with no field: the warehouse with the strongest scene)"),
    ] },
    // [r10-worn-paths]
    Cmd { name: "foot_wear", aliases: &["worn_paths"], effect: Read, run: |cmd, ctx| foot_wear::command(cmd, &ctx.sim.world), help: &[
        ("at", "[x,y] optional: the heat and wear at that point"),
        ("top", "how many of the most trodden cells to list (default 10, at most 200)"),
        ("returns", "cell_m, chunk_m, chunks, cells (walked), worn_cells, bare_cells, max_heat, total_heat, version, half_life_days, thresholds {grass_wear_start, grass_bare, paving_start, paving_full}, hottest [{pos, heat, passes_per_day, grass_wear, paving_wear}], at"),
    ] },
    // [r11-lot-memory]
    Cmd { name: "lot_memory", aliases: &["what_stood_here", "lot_history"], effect: Game, run: |cmd, ctx| lot_memory::command(cmd, &mut ctx.sim), help: &[
        ("at", "[x,y] optional: the history of the lot there (what_stood_here, newest first)"),
        ("top", "how many of the newest traces to list (default 10, at most 200)"),
        ("demolish", "testing, a building id: pull it down now, the lot left vacant (not a tenant, a site or the city's own)"),
        ("change", "testing, a building id: change its trade to `to` (a business key, or shut)"),
        ("age_days", "testing: everything remembered that many days earlier (to see ghosts and slabs fade)"),
        ("returns", "traces, demolished, changed, version, per_lot, max, newest [{id, kind, at, weeks_ago, line}], done, at {lot, vacant, what_stood_here}"),
    ] },
    // [r12-yards]
    Cmd { name: "yards", aliases: &["out_front", "yard_props"], effect: Read, run: |cmd, ctx| yards::command(cmd, &ctx.sim), help: &[
        ("building", "a building id, optional: what its households put out (out_front: kind, label \"Kai's bike\", owner, place) and what is drawn there"),
        ("at", "[x,y] optional: the same for the home on the lot there"),
        ("find", "optional: homes of a kind, nearest `near` first: kids, elderly, hobby, laundry, block, or a thing's key (bike, kid_bike, trike, ball, toys, chalk, plant, chair, laundry, project_bike, tools, grill, surfboard)"),
        ("near", "[x,y] for find (default the origin); `top` how many (default 10); `drawn_only` only homes drawn (free ground worked out)"),
        ("returns", "on, laundry_out, wet, homes_with_spots, drawn {props, homes, by_kind, reach_m, fade_m, far_eye_m}, home {building, name, households, block, pos, out_front, drawn [{kind, owner, pos, yaw}], spots {step, pavement, front, yard, windows}}, found [{building, name, pos, front_dir, distance, out_front}]"),
    ] },
    Cmd { name: "roads", aliases: &["road_condition", "road_budget"], effect: Game, run: |cmd, ctx| nights::roads(cmd, &mut ctx.sim.world), help: &[
        ("funding", "optional 0..1.5: road maintenance funding level (1 = what the network needs to stand still)"),
        ("age_days", "dev, optional: wear every street that many days at yesterday's traffic (the crews work each night unless crews: false; nothing is charged)"),
        ("near", "[x,y] optional: list the pieces nearest it"),
        ("limit", "pieces listed (default 10, worst first)"),
        ("returns", "pieces, lane_km, mean_wear, worn, crumbling, waiting_for_repair, mean_wear_by_land_value {cheap, middle, dear}, budget {funding, need_per_day, allowance_per_day, spent_yesterday, repaired_yesterday, repaired_land_value_yesterday, ledger_today/yesterday, repaired_total}, days, pieces_listed (wear, condition, label, speed_factor, crash_factor, land_value, repair_cost, queue_place, street)"),
    ] },
    Cmd { name: "repair_road", aliases: &[], effect: Game, run: road::repair_road, help: &[
        ("road", "id or [x,y]; default the selected road"),
        ("returns", "repaired, cost, treasury, road (the card); pays the crews' price (lane-m x wear x 6) from the treasury as road maintenance"),
    ] },
    Cmd { name: "rebuild_roads", aliases: &[], effect: Dev, run: dev::rebuild_roads, help: &[
        ("returns", "segments_before, segments, roads_version"),
        ("note", "dev: lays the roads, lots and lanes again from the plan as an implement does, with the current road-building rules (nothing in the plan changes)"),
    ] },
    Cmd { name: "city_story", aliases: &["citystory"], effect: Game, run: city_story::command, help: &[
        ("story", "[r25-stories] a story key or name, random or none; omitted: read only"),
        ("returns", "story (key or null), label, pitch, sets, height_limit, policies, air_rights, landmark, levied_yesterday, spent_yesterday, asked (the player has picked or been offered one)"),
        ("note", "the whole city outside painted districts builds in the story (looks, styles, street kit, skyline, height limit, policies city-wide); a change reaches new building and rebuilds, standing buildings keep their look"),
    ] },
    Cmd { name: "district", aliases: &["districts"], effect: Game, run: |cmd, ctx| districts::district(cmd, &mut ctx.sim.world, &mut ctx.overlays, &mut ctx.tools), help: &[
        ("action", "list (default)|create|paint|erase|set|remove|at|select|layer"),
        ("id", "district id (or district: id or name)"),
        ("at", "[x,y] brush centre"),
        ("radius", "m, default 40"),
        ("polygon", "[[x,y],...]"),
        ("rect", "[[x0,y0],[x1,y1]]"),
        ("residential", "kowloon|suburban|eco|capsule|none"),
        ("commercial", "neon_strip|tech_campus|night_market|tourist|capsule|none"),
        ("industry", "farming|oil|refinery|manufacturing|logistics|fishing|tech|none"),
        ("historic", "bool"),
        ("height_limit", "metres (null or 0 lifts it): nothing new rises over it in the district"),
        ("air_rights", "bool (set): a supertall here buys the air rights over its neighbours"),
        ("no_bike_turn_on_red", "bool (set): Montreal's rule, no right turn on red for cyclists (default off: they may, giving way)"),
        ("rename", "new name"),
        ("on", "bool (layer)"),
    ] },
    Cmd { name: "tourism", aliases: &["tourists"], effect: Game, run: |cmd, ctx| districts::tourism(cmd, &mut ctx.sim.world), help: &[
        ("action", "refresh (re-read attractions now)"),
        ("limit", "tourists listed, default 20"),
        ("returns", "attractiveness, demand, ways in, today's and yesterday's arrivals, spending and tourist tax, hotels, attractions, tourists"),
    ] },
    Cmd { name: "concerns", aliases: &[], effect: Read, run: |cmd, ctx| concerns::command(cmd, &ctx.sim.world), help: &[
        ("days", "daily counts and happiness over the last n days (default 30)"),
        ("concern", "optional one of housing|food|jobs|safety|trash|noise|commute|parking|power|services|nightlife|displacement|other"),
        ("quotes", "recent quotes per concern (default 5)"),
        ("note", "what people complain about, ranked by people this week with the trend against last week, where it comes from, and city happiness (daily, hourly for 48 h)"),
    ] },
    Cmd { name: "committee", aliases: &[], effect: Paid, run: |cmd, ctx| committee::command(cmd, &mut ctx.sim, &mut ctx.committee), help: &[
        ("action", "state (default)|members|appoint {id, seat?}|dismiss {id}|alerts {limit, mark_seen}|check_alerts|projects|implement {project}|dismiss_project {project}|pick_site {project, option}|refresh_sites {project}|report|ask {text} (put a question to the seated members; each answers or declines)|questions {id?, limit?} (the question threads, newest first)|minutes {meeting?}|settings {backend: mock|local|claude, local_url, local_model, claude_model, claude_effort, claude_fallbacks, timeout_s, auto_meetings, veto_allowed, save, test}"),
        ("note", "the mayor's AI committee (docs/AI_COMMITTEE.md): fictional politicians, six seats, alerts, projects; never takes or returns an API key; the backend fields need the player's leave (the Committee window's settings)"),
    ] },
    Cmd { name: "committee_meeting", aliases: &["meeting"], effect: Paid, run: |cmd, ctx| committee::meeting_command(cmd, &mut ctx.sim, &mut ctx.committee), help: &[
        ("start", "bool: call a meeting now (pauses the sim)"),
        ("vote", "{proposal, vote: yes|no|abstain|veto} (the mayor's vote)"),
        ("abstain_rest", "bool"),
        ("fast_forward", "bool: show all; with the stand-in, run to the mayor's vote or the end now"),
        ("transcript_from", "line index"),
        ("returns", "the meeting in session (stage, transcript, proposals with votes and tally) or the last minutes"),
    ] },
    Cmd { name: "diary", aliases: &[], effect: Paid, run: |cmd, ctx| committee::diary(cmd, &mut ctx.sim, &mut ctx.committee), help: &[
        ("citizen", "id"),
        ("refresh", "bool: write it again"),
        ("returns", "day, text, pending (a model still writing: call again), by_model, backend; display only, never in the save"),
    ] },
    Cmd { name: "talk", aliases: &["chat"], effect: Paid, run: |cmd, ctx| committee::talk(cmd, &mut ctx.sim, &mut ctx.committee), help: &[
        ("citizen", "id"),
        ("text", "optional: what the mayor says (at most 300 characters); without it, read the chat"),
        ("memory", "bool: the reply leaves a memory in them (\"Talked to the mayor about ...\", one a game day); default the setting"),
        ("clear", "bool: forget the chat first"),
        ("open", "bool: open (or close) Talk in the person pane (select the citizen to show the pane)"),
        ("returns", "sent (model|stand_in|over_budget), reply (at once with the stand-in), typing (a model still answering: call again without text), lines, status, model_messages_today, daily_budget; through the committee's backend (stand-in offline), never a key"),
    ] },
    Cmd { name: "voices", aliases: &[], effect: Read, run: |cmd, ctx| committee::voices(cmd, &ctx.sim, &ctx.committee), help: &[
        ("limit", "default 20"),
        ("returns", "conversations of spotlit or favourite citizens that got a model's line (template and line), lines_written, diaries_written, backend"),
    ] },
    Cmd { name: "estate", aliases: &["land_market"], effect: Game, run: |cmd, ctx| property::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "summary (default: counters, floors histogram, the billionaire gate, elites with their convoys, NIMBY zones, forms, owners) | pressure ({at: [x,y]} for one point, else every busy cell) | spawn_elite (dev: a billionaire now, needs quiet land) | expand {building} (dev: branch or merge now) | buyout {building} (dev) | drive {citizen, to} (dev)"),
    ] },
    Cmd { name: "ownership", aliases: &[], effect: Read, run: |cmd, ctx| property::ownership(cmd, &ctx.sim.world), help: &[
        ("building", "id: what to highlight when it is selected: the owner and every property with its outline (a rich person's other homes and businesses too)"),
    ] },
    Cmd { name: "corps", aliases: &["corp", "megacorp"], effect: Game, run: |cmd, ctx| corp::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "summary (default: corps with brand/logo, HQ, holdings by use and industry, staff, housing, market share; campuses; rules; biggest companies vs thresholds) | rules {allowed, max_share 0.02-0.25, levy 0-0.2} | promote {building} (dev: its company becomes a mega-corp now) | buy {corp|building, n} (dev) | finish {corp} (dev: HQ now, sites finished) | drive {corp, lot} (road metres from HQ)"),
    ] },
    Cmd { name: "megablock", aliases: &["megablocks", "arcology"], effect: Game, run: |cmd, ctx| megablock::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "summary (default: every block with what is inside, its trips inside/out and sky garden visits; each corp may build or why not; stats) | start {corp?, force} (a corp breaks ground now; force (dev) skips the population, age and holdings gates) | force {corp?, progress 0..1} (dev: start if needed, clear the plots, set the stage; no progress = built and open)"),
    ] },
    Cmd { name: "housing", aliases: &["housing_estate", "housing_estates"], effect: Game, run: |cmd, ctx| housing::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "list (default: every housing estate with its design, state, phase and blocks; the share of the plots estates hold in the city and by district; the limits) | pay_to_finish (the city pays for the rest of one that stands still) | pull_down (the city pulls down what stands unfinished or empty) | start (dev: an estate here now, its ground cleared at once) | finish (dev: its blocks stand finished) | raise (dev: what goes up now has come so far) | people (dev: families of the town move in) | break (dev: its money is gone) | ground (dev: why there is, or is not, room for one here)"),
        ("near", "start, ground: [x,y] within `radius` m of here (else anywhere)"),
        ("radius", "start, ground: meters (default 300)"),
        ("plan", "start, ground: tower | slab | walkup | luxe | house (else what the district builds)"),
        ("bar", "start, ground: what may stand on the ground: empty | old (low houses) | any (default)"),
        ("most", "start: at most so many blocks (4-12)"),
        ("seed", "start: another estate for another number"),
        ("id", "every action on one estate: which"),
        ("phase", "finish: up to the end of this phase (else all of it)"),
        ("progress", "raise: 0 to 1 (default 0.5)"),
        ("share", "people: how many of the homes that stand are lived in (default 0.9)"),
    ] },
    Cmd { name: "campus", aliases: &["university"], effect: Game, run: |cmd, ctx| corp::campus(cmd, &mut ctx.sim.world), help: &[
        ("action", "summary (default) | grow {building, days} (dev: run the campus's days with one annex each, sites finished)"),
    ] },
    Cmd { name: "skyline", aliases: &["towers", "height_limit"], effect: Game, run: |cmd, ctx| skyline::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "summary (default) | limit | sites | start | finish | fund"),
        ("limit", "limit: the city's height limit in metres, null or 0 for none (also cmd height_limit {limit})"),
        ("vertiport_clearance", "limit: bool, keep the approach round the player's vertiports clear (towers there held to 120 m)"),
        ("height", "start: metres (else the developer decides: over the record when demand and money allow)"),
        ("design", "start: deco_spire|bundled|twist|needle"),
        ("at", "start: [x,y] build as near here as a site allows"),
        ("force", "start (dev, default true): skip the money, demand, population and downtown tests (height limits and site rules still hold); sites: list every site that passes the limits"),
        ("rich", "start: give the developers $2B first"),
        ("amount", "fund (dev): dollars to every tower developer (default 1e9)"),
        ("limit_rows", "rows of the ranking and sites (default 15)"),
        ("returns", "summary: limit_m, vertiport_clearance, classes_m, record_m, tallest_planned_m, population_cap_m, demand, classes (standing/rising), towers (id, name, height_m, league, design, developer, lots, pos, under_construction, progress, rank, homes, jobs), ranking (the tallest standing), records, news, developers (name, capital), totals; inspect {building} has a tower block (height_m, rank, rank_label, height_limit_m; for a league tower league, design, developer, lots, pending_lots, site_m2, floors, started_day, topped_out_day, record_bid, progress, days_left)"),
    ] },
    Cmd { name: "pressure", aliases: &["pressures"], effect: Game, run: |cmd, ctx| economy::command(cmd, &mut ctx.sim.world), help: &[
        ("note", "the pressures report section (what the city lacks, by kind)"),
        ("open", "optional: a business kind key (mechanic, car_dealer, golf_range, ...) to open on the vacant lot at `at`"),
        ("at", "[x, y] with open"),
        ("finish", "bool: built at once"),
        ("returns", "pressures (kind, label, business, strength, wanted, have, gap, struggling, wants_more, why, held: why none opens, needs: the lot its business needs (text, uses, min_area_m2, street, waterfront, near, anchors, reach_m)), opened_total, signals, trash, art, waterfront"),
    ] },
    Cmd { name: "pressure_where", aliases: &["show_where"], effect: View, run: economy::show_where, help: &[
        ("kind", "a pressure kind key (fish_gutting, tow_company, ...): show on the map what lot its business needs, as the Economy pane's \"show where\": a post and the reach round each anchor, the vacant lots of its land uses outlined by fit"),
        ("off", "bool: hide it"),
        ("returns", "on, kind, label, held, needs (text, uses, min_area_m2, street, waterfront, near, anchors, reach_m), lots_by_fit, lots (lot, fit: suits | too_small | no_street | not_on_water | no_jetty_room | too_far | taken, center, area_m2, land_use)"),
    ] },
    Cmd { name: "parks", aliases: &[], effect: Read, run: parks::parks, help: &[
        ("returns", "[parks] every park (lots side by side are one park, one name): area, kept 0..1, run_down, litter, dealers, campers, homeless, visits, preserve (left wild), cleanups, cleanup_cost, troubles"),
    ] },
    Cmd { name: "wild", aliases: &[], effect: Read, run: wild::wild, help: &[
        ("returns", "[r34-wild] fire_risk 0..1 and campfire_ban (set at 7:00 on high-risk days), ban_days, fires (brush fires: origin, burning_cells, burnt_cells, incident, out), burnt_cells and burnt_m2, national_parks (name, area_ha, scenery, pull, rangers and rangers_wanted, lookouts, cabins and cabin_guests, campgrounds, visitor_centre, visitors_today/yesterday, tourists_today, entry_fee, cabin_fee, fees_today/yesterday/total), campgrounds (pitches, camper_pitches, taken, free, locals_tonight, tourists_tonight, guests_last_night, night_fee, takings_today/yesterday/total, campfires_now)"),
    ] },
    Cmd { name: "wild_fire", aliases: &[], effect: Game, run: wild::wild_fire, help: &[
        ("at", "[x, y] dev: start a brush fire there, as if a campfire of the nearest campground got away; the fire service answers it"),
        ("risk", "0..1 dev: set the fire risk (and a stiff wind) for it, until the next hourly reading"),
    ] },
    Cmd { name: "park", aliases: &[], effect: Game, run: parks::park, help: &[
        ("building", "any park building of the park"),
        ("clean_up", "bool: pay for a clean-up (litter cleared, dealers moved on for 10 days, campers by it found somewhere else)"),
        ("preserve", "bool: leave it wild as a nature preserve, or make it a kept park again"),
        ("set", "dev: {trash 0..1, dealers 0..4} sets its state"),
    ] },
    Cmd { name: "ferry_estimate", aliases: &[], effect: Read, run: ferry::estimate, help: &[
        ("at", "[x, y] where the terminal would go"),
        ("kind", "ferry_terminal (default) or ferry_terminal_large (car ferries)"),
        ("returns", "[ferries] residents within 500 m, towns off the map, terminals linked, sailings, riders and cars a day, fares against upkeep, or why it cannot go"),
    ] },
    Cmd { name: "dock_boats", aliases: &[], effect: Game, run: ferry::dock_boats, help: &[
        ("building", "a ferry terminal or fishing port"),
        ("look", "how its boats are built: district (as its district is), plain, kowloon, harbor, steam, empire, glass, solar, neon or patchwork; left out, only reports"),
        ("returns", "[r46-boats] boats {look: what they wear, district: what the district gives them, picked: the pick or null}, looks; a boat changes at its next call, and a line between two terminals wears the one's that was there first"),
    ] },
    Cmd { name: "dams", aliases: &[], effect: Read, run: dams::dams, help: &[
        ("returns", "[dams] every hydro plant: output, nameplate and its dam (wall: ends, length, crest footpath; awaiting_wall: placed with the tool, makes nothing yet; automatic: the old arch), and the wall rules"),
    ] },
    Cmd { name: "dam", aliases: &[], effect: Game, run: dams::dam, help: &[
        ("building", "the hydro plant"),
        ("a", "[x, y] one bank (with b: what the wall would be: length_m, span_m, cost, expected_mw, or reason)"),
        ("b", "[x, y] the other bank"),
        ("build", "bool, with a and b: build it (paid; a footpath goes along the crest)"),
        ("step", "bool: the Buildings tool's wall step for this plant (as after placing it; it waits for its wall) or leave it"),
        ("cursor", "[x, y] in the step: the read-out under the pointer"),
        ("click", "[x, y] in the step: first bank, then the far bank (builds)"),
        ("note", "one end within 50 m of the plant, both on dry ground within 30 m of the water, across the plant's river once and roughly square to it, never over a road; no road may then be built over the dam"),
    ] },
    Cmd { name: "shore", aliases: &["waterfront"], effect: Read, run: shore_command, help: &[
        ("returns", "[waterfront] waterfront lots (vacant ones), their frontage, public beaches (open, bathers now), private jetties, the waterfront trades open (beach resorts, pier restaurants, beach bars, boat rentals, waterfront hotels) and their pressures; whether parcels reach the water"),
    ] },
    Cmd { name: "beaches", aliases: &[], effect: Read, run: shore_command, help: &[
        ("returns", "[waterfront] every public beach: access, open (fouled water closes it), note, visitors, swimmers, people_here (the sim's own), draw, capacity, crowded, catchment, appeal (weather and hour), contamination, today's peak and visits"),
    ] },
    Cmd { name: "jetties", aliases: &[], effect: Read, run: shore_command, help: &[
        ("returns", "[waterfront] every private jetty: owner, kind (fishing jetty, cargo quay, restaurant pier, boat pontoon), root, tip, berth, water, loads landed and coming"),
    ] },
    Cmd { name: "waterfront_parcels", aliases: &[], effect: Game, run: shore_command, help: &[
        ("on", "bool, omitted reads: parcels along a road near the water run down to it (on for new cities; a save from before has it off; lots follow at the next implement)"),
    ] },
    Cmd { name: "bus_lane", aliases: &["bus_lanes"], effect: Game, run: road::bus_lane, help: &[
        ("road", "[r42-transit] a street piece (id or [x,y]): the whole street as drawn gets or loses a bus lane (its curb lane each way with two lanes or more)"),
        ("route", "or a bus line's id: every street it drives with room for one"),
        ("on", "bool; left out: only say what there is and what it would cost"),
    ] },
    Cmd { name: "bus", aliases: &[], effect: Game, run: bus::bus, help: &[
        ("action", "select|new_route|add_stop|insert_stop|move_stop|remove_stop|set_buses|set_fare|remove_route|rename|recolour|line|problems|check|select_stop|list|edit|new_line|finish_edit|click|slot|select_metro|two_way"),
        ("on", "two_way: bool, run the line out and back along the far kerbs (true) or round its loop (false)"),
        ("route", "id"),
        ("x", "f"),
        ("y", "f"),
        ("index", "stop index"),
        ("n", "buses"),
        ("name", "rename"),
        ("color", "0..7"),
        ("look", "select_stop: point the camera"),
        ("fare", "set_fare: 0..20"),
        ("points", "check: [[x,y],...] the stops of a line not yet built"),
        ("right", "click: a right-click (removes the stop there)"),
        ("line", "select_metro: metro line id"),
    ] },
    Cmd { name: "subway", aliases: &["metro"], effect: Game, run: |cmd, ctx| subway::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "status (default)|station|line|preview|headway|remove_line|inspect_line|inspect_station|insert_stop|remove_stop|move_stop|set_loop|relay"),
        ("index", "insert_stop: where (omitted: where it belongs); remove_stop, move_stop: which stop"),
        ("on", "set_loop: bool"),
        ("x", "f (station)"),
        ("y", "f (station)"),
        ("stations", "[id or [x,y], ...] (line, preview)"),
        ("points", "[[x,y], ...] (line: places stations where none is near)"),
        ("loop", "bool (line, preview): back to the first station"),
        ("line", "id"),
        ("minutes", "headway"),
        ("headway", "minutes (line)"),
        ("station", "id or [x,y]"),
    ] },
    Cmd { name: "cable", aliases: &["cable_car", "gondola", "cablecar"], effect: Game, run: |cmd, ctx| cable::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "status (default) | site | preview | build | cabins | hours | fare | remove_line | inspect_line | inspect_station"),
        ("kind", "preview, build: gondola (default; a loop of 10-seat cabins, short spans, may turn at stations) | tramway (two 100-seat cabins shuttling between two stations; spans up to 2.1 km)"),
        ("points", "preview, build: [[x, y], ...] the stations in order: an existing station there is used; else one is built (a roof if the building is 14 m or taller, else the lot bought out, else open ground with a way in within 90 m)"),
        ("stations", "preview, build: [id | [x, y] | {at: [x, y], site}, ...] instead of points"),
        ("sites", "preview, build: [\"auto\"|\"ground\"|\"roof\", ...] per point"),
        ("pos", "site: [x, y] where a station would stand (site: auto|ground|roof)"),
        ("line", "id (cabins, hours, fare, remove_line, inspect_line)"),
        ("n", "cabins: cabins on a gondola's loop (more: shorter waits, more seats, more upkeep)"),
        ("open", "build, hours: \"HH:MM\" (default 06:00)"),
        ("close", "build, hours: \"HH:MM\" (default 23:00)"),
        ("fare", "build, fare: 0..25 (gondola 3, tramway 4)"),
        ("station", "inspect_station: id or [x, y]"),
        ("returns", "status: lines (kind, stations, pylons, tallest_pylon_m, cabins, interval_min, capacity_per_hour_each_way, open/close, riders today and yesterday, mean wait, capacity_used, left_behind, sightseers, scenic, upkeep) and stations (site: lot|roof|open_ground, platform_m, boardings, waiting); preview: the figures, ok and refusal (why it cannot be built), supports; build: the line, paid"),
    ] },
    Cmd { name: "timetable", aliases: &["timetables", "schedule"], effect: Game, run: |cmd, ctx| timetable::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "list (default) | get | timeline (= get) | set | preset | default"),
        ("line", "{\"bus\": id} | {\"metro\": id} | \"rail\" | {\"ferry\": terminal id}; or kind (bus|metro|rail|ferry) and id"),
        ("start", "set: first run, \"HH:MM\" or minutes of the day"),
        ("end", "set: last run, \"HH:MM\" (\"24:00\" for midnight)"),
        ("am_rush", "set: [from, to]"),
        ("pm_rush", "set: [from, to]"),
        ("night", "set: bool, a night service through the hours outside start..end"),
        ("values", "set: {morning_rush|day|evening_rush|evening|night: n} or [5 numbers]: buses out (bus) or minutes between departures (metro, rail, ferry)"),
        ("part", "set: one part, with value"),
        ("value", "set: that part's buses or headway"),
        ("standard", "set: true, back to the standard hours and one frequency all day"),
        ("preset", "preset: riders | commuter | all_day | 24h | night_owl | standard; default: the same, for new lines"),
        ("apply", "default: bool, every line takes it too"),
        ("returns", "list: every line's timetable and the city default; get: the timetable, the part running now, and the timeline today and yesterday (hourly boarded, mean wait, waiting, riding, runs, missed; by part)"),
    ] },
    Cmd { name: "metro_line", aliases: &[], effect: Game, run: |cmd, ctx| subway::metro_line(cmd, &mut ctx.sim.world, &mut ctx.tools), help: &[
        ("stations", "[id or [x,y], ...]: clicked in order, as the player does"),
        ("click", "id or [x,y]: one more"),
        ("loop", "bool: click the first station again"),
        ("undo", "bool or n: take back stops"),
        ("finish", "bool: lay the line"),
        ("cancel", "bool: drop the draft first"),
        ("headway", "minutes (finish)"),
        ("tool", "bool (default true): pick the metro line tool, which shows the Metro layer"),
    ] },
    Cmd { name: "find", aliases: &[], effect: Read, run: inspect::find, help: &[
        ("what", "citizens|buildings|lots|parcels|cars|trains|drones|routes|gestures"),
        ("near", "[x,y]"),
        ("radius", "m (default 100 with near)"),
        ("filter", "object; citizens: activity,name,class,visible,spotlight; buildings: land_use,tier,business_kind,name,under_construction,plant,rail,depot,dilapidated (old name derelict); lots: land_use,vacant,park,min_area; cars/trains: kind"),
        ("limit", "default 50"),
    ] },
    Cmd { name: "inspect", aliases: &[], effect: Read, run: inspect::inspect, help: &[
        ("citizen|building|lot|car|train|drone|vehicle|route", "id (vehicle: a private car's record; a unit's car also gets unit)"),
        ("history", "bool: with citizen, building or car, the recorded history (docs/REMOTE.md \"History\"): a car's trip (streets driven with times, re-plans and why, U-turns, stalls and what held it, anger, errands such as the parking hunt; a car gone from the road gives its last trip), a citizen's trips (mode chosen and runner-up, legs, waits, failed routes), life events and last drive, a building's events (built, owners, business opened/closed, households, incidents)"),
        ("unit", "id: an emergency unit: title, kind, station, state, doing, crew (citizen, name, role, out, pos, pose), incident (fire: how_bad, intensity, minutes_to_out, progress, damage; else patient, suspect, people), and for a fire engine at work scene (seconds, water_litres, aim, ladder {yaw_deg, pitch_deg, length, outriggers, tip}, hoses, streams)"),
        ("gesture", "int; with no id, the current selection"),
        ("junction", "[x,y]: the nearest junction's signal, lane arrows per arriving street and left turn waits"),
        ("segment", "id: a road piece: level (ground, viaduct, cutting, tunnel, bridge), levels, heights, flags, the ways it passes over or under"),
        ("road", "id, or [x,y]: the piece a click there picks (else the nearest), as segment, plus road: the road card (kind, lanes, limit, level, run, now {vehicles by kind, bikes, walkers, speed, congestion, queue}, flow, hourly (72 h), decay {wear, condition, effects, wear_per_day, next_condition, repair_cost, queue_place, last_repaired_day}, tolls, crossings, bus_stops, kerb parking)"),
        ("toll", "int: a toll booth in full (traffic, lorries, free, avoided, queue, hourly)"),
        ("ship", "id (landscape.ships): a ferry or freighter: title, doing, passengers, cargo, route; a ferry terminal or shipping port building also gets routes (to, ships, headway_min, next_departure, next_why: turn/called/extra/emergency, waiting, cars_waiting, passengers_today)"),
    ] },
    Cmd { name: "replay", aliases: &["trip_replay"], effect: Read, run: insight::replay, help: &[
        ("car|citizen", "id: the car's trip on the road (or its last), or the citizen's drive under way (or their last)"),
        ("step_m", "optional: keep a point only every this many metres"),
    ] },
    Cmd { name: "get", aliases: &["dump"], effect: Read, run: insight::get, help: &[
        ("kind", "citizen|building|lot|zone|household|car|vehicle|train|facility|route|unit|incident|drone|bot|metro|metro_line|owner|cab|ship|tourist|segment|node"),
        ("id", "\"idx:version\" (incident, segment, node: a number): every saved field of that entity"),
        ("field", "instead of kind: a field of the world itself (\"?\" lists them), e.g. economy, estate, services"),
        ("path", "optional dotted path into the value (\"business.stock\", \"route.0\")"),
        ("max_bytes", "default 4000000; bigger answers ask for a narrower path"),
    ] },
    Cmd { name: "query", aliases: &[], effect: Read, run: insight::query, help: &[
        ("kind", "as get"),
        ("filter", "{dotted path: value | \"substring\" | {min, max}}; a string also matches an enum variant (\"activity\": \"Driving\")"),
        ("fields", "[dotted paths] to return (default: every field)"),
        ("offset", "default 0"),
        ("limit", "default 50, max 2000"),
    ] },
    Cmd { name: "lane_use", aliases: &[], effect: Game, run: junction::lane_use, help: &[
        ("junction", "[x,y]"),
        ("approach", "[x,y] on the arriving street"),
        ("lanes", "[\"L\", \"S+R\", ...] leftmost first (L, S, R joined with +), or \"reset\" for the demand-chosen default"),
    ] },
    Cmd { name: "intersection", aliases: &[], effect: Game, run: |cmd, ctx| junction::command(cmd, &mut ctx.sim.world, &mut ctx.tools), help: &[
        ("at", "[x,y] near a junction or crosswalk (default: the editor's)"),
        ("signal", "auto|signals|none"),
        ("greens", "[seconds per phase, ...] (phases as listed) or \"default\""),
        ("left_arrow", "auto|always|never"),
        ("arrow_seconds", "3..30"),
        ("left_turns", "bool: allow (true) or forbid every left"),
        ("no_left", "[approach index or [x,y], ...]: approaches with the left forbidden (the rest allowed)"),
        ("priority", "[[approach index or [x,y], \"auto|priority|give_way|stop\"], ...] or \"reset\": who goes first without signals (r23-roads)"),
        ("all_way_stop", "bool: every approach stops, then first come first served"),
        ("no_bike_turn_on_red", "bool: a sign forbidding cyclists' right turn on red here (default off: they may, giving way; r29-cycling)"),
        ("approach", "index or [x,y] (with lanes)"),
        ("lanes", "[\"L\", \"S+R\", ...] leftmost first, or \"reset\""),
        ("crossing", "index or [x,y]"),
        ("upgrade", "none|button|footbridge|removed (with crossing; a footbridge replaces the crosswalk under it and its close neighbours over the same street; removed: no crossing there at all, walkers go round)"),
        ("open", "bool: show the Intersection editor modal"),
        ("close", "bool"),
        ("select_approach", "index (open)"),
        ("select_crossing", "walk crossing index (open)"),
        ("lane_menu", "[approach, lane] or null: open that lane's options menu in the editor"),
        ("hover_lane", "[approach, lane] or null: show that lane's moves as hovered"),
        ("returns", "intersection: at, signalized, rule, approaches (lanes, offered, left_forbidden), phases (green_s, running), crossings (upgrade, signalised, button_light, crosswalk_kept, crosswalk_removed); done; editor_open"),
    ] },
    Cmd { name: "crosswalk", aliases: &["crosswalks"], effect: Game, run: |cmd, ctx| crosswalk::command(cmd, &mut ctx.sim.world), help: &[
        ("action", "list (default)|place|move|remove|undo: the Crosswalk tool's mid-block crosswalks (r27-crossings)"),
        ("at", "[x,y]: a street (place) or a placed crosswalk (move, remove)"),
        ("to", "[x,y]: where to move it"),
        ("kind", "zebra (default)|button|footbridge"),
    ] },
    Cmd { name: "level_crossings", aliases: &["level_crossing", "crossings", "rail_crossings"], effect: Read, run: |cmd, ctx| crossings::command(cmd, &ctx.sim.world), help: &[
        ("at", "[x,y]: the nearest level crossing (within radius, default 60 m)"),
        ("index", "int: that crossing"),
        ("returns", "count, shut_now, crossings: index, node, at, guard (barriers|lights|footpath gates: barriers on streets of 3+ lanes), phase (open|warning|lowering|closed|raising), lights_flashing, closed_to_traffic, barrier_down (0 up..1 down), train_over, eta_s, trains_coming [{train, seconds}], vehicles_waiting, people_waiting, trains_last_hour, trains_per_hour, trains_total, closures, closure_s, average_closure_s, vehicles_held, average_wait_s, trains_held, stand_downs, lifted, arms [{segment, away, lanes_in, lanes_out, stop_line_m, barrier, barrier_length_m}]"),
    ] },
    Cmd { name: "tow_car", aliases: &["tow", "boot"], effect: Game, run: city::tow_car, help: &[
        ("car", "a car id on the road (it pulls over first)"),
        ("vehicle", "or a vehicle record id (parked or driving)"),
        ("returns", "tow_job, vehicle, company (null: an out-of-town firm)"),
    ] },
    Cmd { name: "stadium_game", aliases: &["game_day"], effect: Game, run: city::stadium_game, help: &[
        ("building", "a stadium's id: it plays a game today (gates open 16:30, kick-off 19:00, final whistle 21:15)"),
        ("returns", "building, game_today, gates_open, kickoff, final_whistle (minutes of the day), phase, away_cars_parked, away_cars_driving_in"),
    ] },
    Cmd { name: "airlift", aliases: &["chinook"], effect: Game, run: city::airlift, help: &[
        ("car", "a vehicle id on the road: a heavy-lift helicopter flies in, slings it and flies it away (a resident's car to the pound); costs the treasury"),
        ("returns", "airlift, at, from, to, pound, hook_tick, end_tick"),
    ] },
    Cmd { name: "tracks", aliases: &["gravel_roads"], effect: Read, run: offroad::tracks, help: &[
        ("", "[r34-offroad] every gravel road and dirt track: way, surface, label, metres, lanes, limit_kmh, muddy, pave_cost, who may drive it; muddy (rain on the dirt tracks); rules (limits, who, zoning, land value, pave cost)"),
    ] },
    Cmd { name: "add_track", aliases: &[], effect: Game, run: offroad::add_track, help: &[
        ("points", "[[x,y],...]: a gravel road or dirt track (one lane each way) laid now, as the Road tool's Surface dial draws one"),
        ("surface", "gravel (default) | dirt"),
        ("returns", "way, surface, pieces, pave_cost"),
    ] },
    Cmd { name: "pave", aliases: &["pave_track"], effect: Game, run: offroad::pave, help: &[
        ("at", "[x,y]: the gravel road or dirt track nearest (within 12 m) is paved into a street (kerbs, pavements, asphalt) at a cost from the treasury"),
        ("way", "or the way's number (tracks lists them)"),
        ("check", "true: only the cost"),
        ("surface", "gravel | dirt: instead turn the street there (one lane each way) into a track, free"),
        ("returns", "way, message, treasury (check: way, surface, pave_cost)"),
    ] },
    Cmd { name: "military", aliases: &["military_base", "army_base"], effect: Game, run: offroad::military, help: &[
        ("", "[r34-offroad] the military base: its card (base: name, step, step_name, size_m, jobs, workers, fee_per_day, fee_today, fee_total, noise_reach_m, noise_weight, fleet, vehicles_out, chinooks, chinooks_up, event, runs, convoys, exercises, flyovers, upgrade_cost, next_step, upgrade_problem), footprint, gate, center, pads, chinooks_parked, vehicles_out, vehicles_parked, flights, parts [{kind, at, size, floors}]"),
        ("place", "[x,y]: put it down behind the street nearest (its gate on it); with check: true only whether and where (ok, name, footprint, gate, cost | reason)"),
        ("upgrade", "true: step it up (Outpost, Garrison, Base, Major base): its ground grows back and sideways, what grew there bought out"),
        ("event", "routine | convoy | exercise | flyover: today's event (a flyover takes off now)"),
        ("convoy", "true: a convoy sets off for the map edge now (back in two hours); recall: true brings it back now"),
        ("flyover", "true: a Chinook takes off on a loop over town now"),
    ] },
    Cmd { name: "parking_price", aliases: &[], effect: Game, run: city::parking_price, help: &[
        ("building", "id of a parking lot the city runs"),
        ("price", "the fee, 0..50"),
        ("returns", "building, price (as set, clamped)"),
    ] },
    Cmd { name: "select", aliases: &[], effect: View, run: inspect::select, help: &[
        ("citizen|building|car|vehicle|bot", "id (vehicle: a parked car; bot: a delivery robot)"),
        ("unit", "id: an emergency unit (fire engine, police car, ambulance) driving or standing on scene (see units); a click on one picks it the same way"),
        ("toll", "int: a toll booth"),
        ("road|segment", "id or [x,y]: a street piece"),
        ("ship", "id: a ferry or freighter (landscape.ships)"),
        ("drone", "id: a drone taxi or helicopter (find {what: drones} lists them): its card says where it is going and who is aboard"),
        ("rv", "int: a camper or van at the kerb (society.rv_list id): lived in or abandoned, and its tow"),
        ("at", "[x,y] picks like a click right there from close by (vehicles, people, booths, campers, parked cars at the kerb, then the road piece, then lots); nothing clears"),
        ("aim", "[x,y,h]: a click from the camera as it stands at the point h m above the ground at [x,y] (or `at` with `click: true`): picks along the ray, so a tower by its walls and an aircraft in the air; from more than 320 m out no people, robots or parked cars, from more than 700 m no cars"),
    ] },
    Cmd { name: "selected", aliases: &[], effect: Read, run: |_, ctx| Ok(inspect::selected_detail(&ctx.sim, *ctx.selection, ctx.tools.route_sel, &ctx.assets, &ctx.tools.favorites)), help: &[
        ("", "full detail of what the player has selected: a car with why (reason, text, by), jam (chain to the head of the queue, head_reason, cycle), trip (elapsed_min, expected_min, anger), lanes, driver, cargo; a citizen (and driving_car); a building; a parked car; the bus line picked (bus_line)"),
    ] },
    Cmd { name: "flags", aliases: &[], effect: View, run: flags::flags, help: &[
        ("since", "flag id: only newer ones"),
        ("clear", "bool: empty the list after reading"),
    ] },
    Cmd { name: "flag", aliases: &[], effect: Files, run: flags::flag, help: &[
        ("note", "text: flag the current selection, as F8 does in game"),
    ] },
    Cmd { name: "viewer", aliases: &[], effect: View, run: viewer::viewer, help: &[
        ("action", "status (default) | open | close | toggle | select | next | prev | list | screenshot: the building viewer (top bar Viewer, or X): one building at a time on a turntable"),
        ("source", "city (the buildings standing) | catalogue (every style the generator makes, in seeded variants) | notes"),
        ("building", "id: show this city building (a tenant shows the building it rents in)"),
        ("style", "a style key (PencilTower) or label (\"pencil tower\"): show it from the catalogue"),
        ("variant", "0-based variant of the catalogue style (tier, height, seed)"),
        ("note", "note id: show what it is about (the Notes list)"),
        ("step", "int: move through the list shown, as the arrows do (next and prev are 1 and -1)"),
        ("filter", "{search, group (a catalogue section), form, land_use, district, story, business, tier, noted}; null or \"\" clears one"),
        ("clear_filters", "bool"),
        ("go_to", "bool: \"Go to it in the city\": select the building shown, fly the camera to it and close the viewer (applied in the next egui pass)"),
        ("light", "day | night (or night: bool); lights: bool (window lights and signs); auto_rotate: bool"),
        ("yaw", "degrees round the building (stops the turning); pitch: degrees above the floor; zoom: 0.25..4, 1 frames it; reset_view: bool"),
        ("inspiration", "a picture of the Inspirations folder (the end of its path, e.g. Hong_Kong/x.jpg) shown beside the building, or none"),
        ("path", "with screenshot: optional .png (see files); default screenshots/viewer-<ms>.png: the turntable image alone, written once the building has stood a moment; opens the viewer"),
        ("offset", "with list: default 0; limit: default 50, max 1000; the rows of the list shown (city, catalogue or notes) after the filters"),
    ] },
    Cmd { name: "building_notes", aliases: &["notes"], effect: Files, run: viewer::building_notes, help: &[
        ("action", "list (default) | get | set | reply | resolve | reopen | delete: the notes left in the building viewer, kept in building_notes.ron in the game's folder (not in a save), as work items"),
        ("id", "note id (get, reply, resolve, reopen, delete; set with id changes the text)"),
        ("building", "id: a city building (list: its notes; set: a new note on it)"),
        ("style", "a style key or label (list: its notes; set: a new note on it)"),
        ("text", "set: the note; reply: the answer; resolve: an optional closing answer"),
        ("by", "who writes (default claude)"),
        ("status", "list: open (default) | resolved | all; kind: building | style; this_city: bool (only this game's buildings)"),
    ] },
    Cmd { name: "favourite", aliases: &["favorite"], effect: View, run: flags::favourite, help: &[
        ("citizen", "id"),
        ("on", "bool, omitted toggles"),
    ] },
    Cmd { name: "tool", aliases: &[], effect: View, run: tool::tool, help: &[
        ("name", "inspect|road|zone|edit|bulldoze|power|transit|rail"),
        ("preset", "Path|Rail|Lane|Street|Avenue|One-way|Ramp|Highway|Tunnel|Roundabout (Tunnel switches the view underground, the others back to ground)"),
        ("road_type", "Path|Street|One-way|Highway: the Road tool's type (its usual lanes unless the lanes set suit it; the level is kept)"),
        ("draw_method", "straight|curved|circle|topology: how the Road tool draws (circle: click the centre, then the edge; topology: legs too steep are laid up the hill along the way found, with hairpins) [r19-hillx]"),
        ("edit_drag", "{from: [x,y], to: [x,y]}: the Edit tool's press and drag (a junction moves every road attached; with selected_gesture set first, that road's own point comes off the junction)"),
        ("edit_insert", "{at: [x,y], to?: [x,y]}: [r25-roadfix] a point put into the road under at (on its line, so its shape stays), moved to to if given; one undo step; reply edit_insert {gesture_id, index, at, points}"),
        ("point_level", "{at: [x,y], level?: m, step?: m}: [r19-hills] the Edit tool's picked point set to level m above the ground (or step m higher, negative lower); a junction moves with every road meeting there; reply point_level {at, level, roads, status, grade_warnings}"),
        ("selected_gesture", "id: the road picked in the Edit tool"),
        ("elevation", "road tool level for the next point, m (-20..24)"),
        ("depth", "underground|ground|sky: the view layer"),
        ("draw", "[[x,y,level?],...]: the road being drawn, for its preview"),
        ("cursor", "[x,y]: where the pointer stands for the road preview (until the mouse is used)"),
        ("diameter", "roundabout 24..240 m"),
        ("ring_lanes", "roundabout 1|2|3"),
        ("ring_at", "[x,y]: show the roundabout preview there as if hovered (until the mouse is used)"),
        ("kind", "sub-mode of the active tool"),
        ("mode", "zone tool: polygon|brush|marquee"),
        ("radius", "zone brush radius m"),
        ("unzone", "bool"),
        ("industry", "zone tool sub-zone for industrial land: auto|farming|oil|..."),
        ("sub_zone", "zone tool sub-zone for commercial land: auto|neighbourhood|retail|offices|leisure"),
        ("land_use", "(or none: the brush unzones)"),
        ("lanes_fwd", ""),
        ("lanes_bwd", ""),
        ("tracks", "[r41-rail] rail track: 2 double (default) or 1 single"),
        ("curved", ""),
        ("show_routes", ""),
        ("route", "id"),
        ("build_search", "text: [r19-buildsearch] the Build window's search (name, kind or use, word starts, any case), typed into its box (the window opens); reply build_search {query, hits: [{label, category, group, score, building, one_per_city_taken}], picked}, best first"),
        ("pick", "bool, with build_search: pick the best match as Enter does (that item's tool and preset)"),
    ] },
    Cmd { name: "camera", aliases: &[], effect: View, run: camera::camera, help: &[
        ("look_at", "[x,y]"),
        ("x", ""),
        ("z", ""),
        ("distance", "12..2500"),
        ("yaw", "rad"),
        ("pitch", "rad"),
        ("follow", "citizen/car id or {citizen|car|bot|building: id}; any camera command ends a follow"),
        ("mode", "orbit|walk|drive"),
        ("bookmark_save", "1..4: keep the orbit view in that bookmark (Shift+F1..F4 in game)"),
        ("bookmark", "1..4: fly to that bookmark's view (F1..F4 in game)"),
    ] },
    Cmd { name: "nav", aliases: &[], effect: View, run: nav::nav, help: &[
        ("do", "pan_up|pan_down|pan_left|pan_right|zoom_in|zoom_out|rotate_left|rotate_right|tilt_up|tilt_down (as the on-screen pad's buttons), north, reset"),
        ("seconds", "how long the move is held, default 0.25"),
        ("set", "{scroll: auto|zoom|pan, pad: auto|on|off, pan_speed, zoom_speed, turn_speed (0.1..5), invert_zoom, invert_scroll_pan, invert_tilt, left_drag_pan, drag_look}"),
        ("note", "reads back the settings, whether raw mouse motion is trusted, the last scroll's kind and the camera"),
    ] },
    Cmd { name: "drive", aliases: &[], effect: View, run: drive::drive, help: &[
        ("start", "bool: into a car on the street nearest the camera (or `at`), the game at 1x; `heading` rad to face"),
        ("at", "[x,y] where to start"),
        ("ticks", "1..900: drive this many sim ticks right now with the controls below (car physics and traffic together)"),
        ("seconds", "0..60: hold the controls below that long in real play instead"),
        ("throttle|brake", "0..1"),
        ("steer", "-1 (left)..1 (right)"),
        ("handbrake|horn", "bool"),
        ("assist", "bool: lane assist"),
        ("view", "chase|bonnet"),
        ("stop", "bool: out of the car, back to Orbit over it"),
        ("note", "reads back pos, speed_kmh, street, limit_kmh, on_road, in_tunnel, bumps, held_behind (traffic queued behind the car), red_runs"),
    ] },
    Cmd { name: "input", aliases: &[], effect: View, run: nav::input, help: &[
        ("frames", "[[event, ...], ...] one list a frame, or {wait: n}; events {cursor:[x,y]} {leave:true} {button:left|right|middle, down} {wheel:[x,y], unit: line|pixel} {pinch: f} {rotate: deg} {raw:[dx,dy]} {key: \"W\"|\"PageUp\"|..., down}"),
        ("drag", "{button, from:[x,y], to:[x,y], frames: 20, hold: [\"Alt\"|\"Shift\"]}: press, move, release"),
        ("note", "synthetic window input (logical px), as a laptop or remote desktop sends it; the real cursor is not moved"),
    ] },
    Cmd { name: "follow", aliases: &[], effect: View, run: follow::follow, help: &[
        ("citizen|car|bot|building|vehicle", "id, or the selection"),
        ("stop", "bool: end the follow (also on: false)"),
        ("pov", "bool: look through their eyes (Walk view) or back to orbit"),
        ("fly", "bool, default true: fly in smoothly first"),
        ("note", "the camera stays on it (pan locked, rotate and zoom free) until stopped, Esc, or it is gone"),
    ] },
    Cmd { name: "zoom_to", aliases: &["zoom"], effect: View, run: follow::zoom_to, help: &[
        ("citizen|car|bot|building|vehicle", "id, or the selection"),
        ("at", "[x,y] instead of a thing"),
        ("distance", "m (default by kind)"),
        ("pitch", "rad (default 0.62)"),
        ("note", "a smooth move of 0.7..2.2 s; replies at once"),
    ] },
    Cmd { name: "gift", aliases: &[], effect: Game, run: follow::gift, help: &[
        ("citizen", "id, or the selected citizen"),
        ("amount", "default 1000"),
        ("note", "from the treasury to their household (booked as gifts to residents)"),
    ] },
    Cmd { name: "overlay", aliases: &[], effect: View, run: look::overlay, help: &[
        ("active", "the map layer to show, or none (layers are exclusive: showing one hides the others)"),
        ("layer", "zoning|land_value|districts|traffic|traffic_types|paths|people|pollution, a land survey layer (farmland|oil|geothermal|rock|sand|water|shipping|best_industry|best_farming|best_oil|best_refinery|best_manufacturing|best_logistics|best_fishing|best_tech), or projects (the dim other-projects switch, not a layer)"),
        ("on", "bool, omitted toggles; on hides every other layer"),
        ("land", "a land survey layer key, or none"),
        ("junction", "route_view on a selected street: a or b (the junction at that end) or none (the street)"),
        ("<layer name>", "bool (older form): true shows it alone, false hides it if it shows"),
    ] },
    Cmd { name: "lighting", aliases: &[], effect: View, run: look::lighting, help: &[
        ("follow_clock", "bool"),
        ("hour", "0..24 (also unpins from the clock)"),
        ("weather", "bool: draw the weather (rain, snow, fog, wet streets); the sim's weather is unchanged"),
    ] },
    Cmd { name: "heat_vision", aliases: &["heat"], effect: View, run: look::heat_vision, help: &[
        ("on", "bool, omitted toggles: the drone thermal camera view (also key H)"),
    ] },
    Cmd { name: "photo_mode", aliases: &["photo"], effect: View, run: look::photo_mode, help: &[
        ("on", "bool, omitted toggles: hide every pane, bar, label and pin so screenshots show the city alone (also key F10)"),
        ("size", "[w, h]: also set the window's size in physical pixels (for screenshots of a known size); reply `window` is the size now"),
    ] },
    Cmd { name: "vehicle_show", aliases: &[], effect: View, run: look::vehicle_show, help: &[
        ("at", "[x, y]: [r45-cars] set vehicle models down here for a picture (drawn only: the sim knows nothing of them, nothing is saved)"),
        ("models", "a list of models {body, class, livery, paint 0..11, wear 0..2, tuned, boxed} with the names a save uses (\"Sedan\", \"Mid\", {\"Fleet\": [7, 0]}); left out: one of every body"),
        ("heading", "radians, default 0: the way they face; a list stands side by side to the right"),
        ("spacing", "meters from one to the next, default 3.2"),
        ("people", "people in the seats of each, from the driver's on; default 0"),
        ("off", "bool: take them all away; every call replaces the ones before"),
    ] },
    Cmd { name: "graphics", aliases: &["quality"], effect: View, run: look::graphics, help: &[
        ("quality", "auto|low|medium|high: pin the graphics tier (pin one before screenshots that must compare) or hand it back to the frame-rate throttler; omitted reports the setting, the tier in force, the smoothed frame time and the effects on the camera"),
        ("weathering", "bool: [r12-grime] grime and soft edges drawn (shader weathering on walls, pavements and lot floors); for this run only, the Settings checkbox saves it"),
        ("power_icons", "bool: [r18-power] the outage icons over buildings losing power, for this run (the View window's checkbox saves it)"),
        ("tone", "agx|tony|aces|filmic: [r36-light] the tone curve, for this run (ACES by default)"),
        ("tilt_shift", "bool: [r36-light] photo mode's tilt-shift focus, for this run (the View window's Lighting checkbox saves it)"),
    ] },
    Cmd { name: "screenshot", aliases: &[], effect: Files, run: files::screenshot, help: &[
        ("path", "optional .png (see files); default screenshots/shot-<unix ms>.png; written a frame or two later"),
    ] },
    Cmd { name: "events", aliases: &[], effect: Read, run: events::events, help: &[
        ("since", "seq"),
        ("limit", "default 500"),
    ] },
    Cmd { name: "thoughts", aliases: &[], effect: Read, run: events::thoughts, help: &[
        ("limit", "default 50"),
    ] },
    Cmd { name: "report", aliases: &[], effect: Read, run: review::report, help: &[
        ("sections", "optional subset of overview, people, economy, land, services, industry, society, alerts, history (default all but history): the one-call city review"),
        ("history_days", "days of the history section (default 30, max 365)"),
    ] },
    Cmd { name: "industry", aliases: &[], effect: Game, run: |cmd, ctx| map::industry(cmd, &mut ctx.sim.world), help: &[
        ("lot", "lot id, or"),
        ("polygon", "[[x, y], ...] area, or"),
        ("pos", "[x, y] (query only)"),
        ("kind", "farming | oil | refinery | manufacturing | logistics | fishing | tech | mining | smelting | factory_farming | none: sets the industry sub-zone bias (none hands the area back to the ground); omit to query the ground, contamination and industry weights of the lot"),
    ] },
    Cmd { name: "map", aliases: &[], effect: Read, run: review::map, help: &[
        ("cell_m", "cell size in metres, default 100 (grown to keep at most 400 cells)"),
        ("layer", "summary (table of cells) | population | land_value | jobs | hunger | vacancy | power | traffic | fertility | oil | contamination | industry | crime | homeless | trash (grid + ASCII heat map)"),
    ] },
    Cmd { name: "history", aliases: &[], effect: Read, run: review::history, help: &[
        ("keys", "optional daily/hourly series names (default all)"),
        ("days", "last n days (default all kept, up to 365)"),
    ] },
    Cmd { name: "list", aliases: &[], effect: Read, run: review::list, help: &[
        ("what", "businesses|buildings|citizens|lots|routes|plants|facilities"),
        ("sort", "column"),
        ("desc", "bool"),
        ("filter", "{column: substring | value | {min, max}}"),
        ("fields", "[columns] (id always kept)"),
        ("offset", "default 0"),
        ("limit", "default 50, max 1000"),
    ] },
    Cmd { name: "export", aliases: &[], effect: Files, run: files::export, help: &[
        ("path", "optional .json (see files); default exports/city-<unix ms>.json: report + map + history + every row of every list"),
    ] },
    Cmd { name: "directory", aliases: &[], effect: View, run: |cmd, ctx| directory::directory(&ctx.sim.world, &mut ctx.windows, cmd), help: &[
        ("kind", "businesses|people (default businesses)"),
        ("sort", "businesses: name|kind|owner|district|street|staff|revenue_today|revenue_yesterday|profit_yesterday|money|rating|footfall|state; people: name|age|class|income|job|home|household|mood|health|commute|favourite|friends|status"),
        ("desc", "bool"),
        ("search", "words to find in name, kind, owner, street, district, workplace, home"),
        ("district", "district name"),
        ("business_kind", "businesses: a kind key"),
        ("state", "businesses: building|shut|broke|no_staff|open|closed"),
        ("class", "people: low|middle|high|elite"),
        ("status", "people: working|at_home|asleep|out|travelling|ill|homeless|arriving|away"),
        ("offset", "default 0"),
        ("limit", "default 50, max 1000"),
        ("show", "bool: also open City Data's Directory page with these settings"),
        ("note", "the rows of City Data's Directory tab, sorted and filtered by the page's own code; missing values sort last"),
    ] },
    Cmd { name: "build_highlight", aliases: &[], effect: View, run: window::build_highlight, help: &[
        ("category", "a Build section (power|services|transit|rail|water|attractions), a sub-section (safety, health and education, sanitation, parking, metro, buses...) or a kind (health, police, fire, school, metro_station, coal...): opens the Build window there (a kind also picks it, as a click on its tile) and highlights those buildings on the map with their service areas"),
        ("off", "bool: close the Build window (the highlight goes with it)"),
        ("note", "no fields: what is highlighted now and the summary (worked out the frame after a change)"),
    ] },
    Cmd { name: "window", aliases: &[], effect: View, run: window::window, help: &[
        ("name", "a tool window: lines|view (or land)|alerts|saves|settings|help|dev, or build (the Build window; section roads|zoning|parks|districts|power|services|transit|rail|water|attractions), new_game, title (the title screen), history (the Game history window); the old report names city|economy|taxes|market|people|power|transit|emergencies|districts|tourism open their City Data tab or page"),
        ("open", "bool, omitted toggles"),
        ("sub", "with a City Data name: the sub-tab (people's old tab overview|concerns|social works too)"),
    ] },
    Cmd { name: "city_data", aliases: &[], effect: View, run: window::city_data, help: &[
        ("tab", "city|economy|market|people|services|directory (omitted with open: the page it was on)"),
        ("sub", "the tab's sub-tab: city overview|land|districts|skyline|tourism; economy overview|cash_flow|ledger|taxes; market goods|businesses|trade; people population|inequality|concerns|social|favourites; services power|transit|emergencies; directory businesses|people (omitted: the tab's last one)"),
        ("open", "bool; omitted with a tab opens; no fields reports the view and the list of tabs"),
        ("scroll", "points from the page's top to scroll to (for screenshots of long pages)"),
        ("sort", "{table, col, desc}: sort a page's table by column col (0-based; omitted: the given order), as clicking its heading does"),
        ("note", "the full-screen City Data view (J in the game, Esc closes); status.city_data says what it shows"),
    ] },
];

#[cfg(test)]
mod dispatch_tests {
    use super::*;
    use crate::assets::GameAssets;
    use crate::camera::{CameraMode, WalkState};
    use crate::render::{Lighting, Overlays, RenderStats};
    use nd_sim::GestureId;
    use crate::sim::Sim;
    use crate::tools::{EffectivePlan, Selection, ToolState};
    use crate::ui::{Saves, UiFlags};
    use bevy::diagnostic::DiagnosticsStore;
    use bevy::ecs::system::RunSystemOnce;

    /// A headless app holding everything `Ctx` borrows (no window, no
    /// renderer, no files read).
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut committee = crate::committee::CommitteeRt::default();
        committee.settings = Default::default();
        committee.courier = nd_minds::committee::Courier::mock();
        app.insert_resource(Sim::new())
            .insert_resource(GameAssets::for_tests())
            .insert_resource(committee)
            .insert_resource(Saves::default())
            .init_resource::<ToolState>()
            .init_resource::<Selection>()
            .init_resource::<EffectivePlan>()
            .init_resource::<UiFlags>()
            .init_resource::<Overlays>()
            .init_resource::<Lighting>()
            .init_resource::<CameraMode>()
            .init_resource::<WalkState>()
            .init_resource::<crate::camera::CameraFollow>()
            .init_resource::<crate::camera::CameraFly>()
            .init_resource::<EventLog>()
            .init_resource::<History>()
            .init_resource::<WindowRequests>()
            .init_resource::<RenderStats>()
            .init_resource::<DiagnosticsStore>()
            .init_resource::<crate::frame_stats::FrameStats>()
            .init_resource::<crate::flags::ClaudeFlags>()
            .init_resource::<crate::build_highlight::BuildHighlight>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<crate::city_reset::CityEpoch>()
            .init_resource::<crate::viewer::Viewer>()
            .init_resource::<crate::render::Turntable>()
            .init_resource::<crate::render::land_tiles::PickedTile>()
            .init_resource::<crate::viewer::notes::BuildingNotes>()
            .init_resource::<crate::nav::NavSettings>()
            .init_resource::<crate::nav::NavInput>()
            .init_resource::<crate::nav::NavPad>()
            .init_resource::<crate::nav::NavRemote>()
            .init_resource::<crate::drive::Drive>()
            .init_resource::<crate::render::show_cars::VehicleShow>()
            .insert_resource(crate::audio::Sound::silent());
        app
    }

    /// [r25-camwalk] (P25-2) In walk mode a `camera` with a distance is an
    /// orbit's: it leaves the walk and the orbit keeps the pose given; a
    /// `look_at` alone moves the walk.
    #[test]
    fn a_camera_distance_leaves_walk_mode() {
        let mut app = app();
        app.world_mut().spawn((crate::camera::OrbitCamera { target: Vec3::ZERO, yaw: 0.7, pitch: 0.85, distance: 400.0, lift: 0.0 }, Transform::default()));
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Walk;
        let (code, body) = send(&mut app, json!({"cmd": "camera", "look_at": [40.0, 30.0]}));
        assert_eq!(code, 200, "{body}");
        assert_eq!(body["camera"]["mode"], json!("walk"));
        let (code, body) = send(&mut app, json!({"cmd": "camera", "look_at": [40.0, 30.0], "distance": 200.0}));
        assert_eq!(code, 200, "{body}");
        assert_eq!(body["camera"]["mode"], json!("orbit"), "{body}");
        assert_eq!(body["camera"]["distance"], json!(200.0));
        assert!(app.world().resource::<WalkState>().keep_orbit);
    }

    /// [sound] `audio` reads the mixer, sets sliders (refusing nonsense)
    /// and names its cues; with no sound card it says so.
    #[test]
    fn audio_reads_and_sets_the_mixer() {
        let mut app = app();
        let (code, body) = send(&mut app, json!({"cmd": "audio"}));
        assert_eq!(code, 200, "{body}");
        assert_eq!(body["status"]["playing"], json!(false));
        assert!(body["beds"]["weights"].is_object() && body["voices"]["ui_cap"].as_u64() == Some(8));
        let (code, body) = send(&mut app, json!({"cmd": "audio", "set": {"master": 0.3, "muted": true, "unfocused": "duck"}}));
        assert_eq!(code, 200, "{body}");
        assert_eq!(body["settings"]["master"], json!(0.3f32));
        assert_eq!(body["settings"]["muted"], json!(true));
        assert_eq!(body["settings"]["unfocused"], json!("duck"));
        let (code, _) = send(&mut app, json!({"cmd": "audio", "set": {"master": 2.0}}));
        assert_eq!(code, 400);
        let (code, _) = send(&mut app, json!({"cmd": "audio", "set": {"volume": 1.0}}));
        assert_eq!(code, 400);
        let (code, _) = send(&mut app, json!({"cmd": "audio", "play": "kazoo"}));
        assert_eq!(code, 400);
        let (code, _) = send(&mut app, json!({"cmd": "sound", "play": "click", "set": {"muted": false}}));
        assert_eq!(code, 200);
        // [sound] The spot groups: set one, refuse nonsense, read the spots.
        let (code, body) = send(&mut app, json!({"cmd": "audio", "set": {"spots": {"horns": 0.25}}}));
        assert_eq!(code, 200, "{body}");
        assert_eq!(body["settings"]["spots"]["horns"], json!(0.25f32));
        assert_eq!(body["settings"]["spots"]["transit"], json!(1.0f32));
        assert!(body["spots"]["held"].is_array() && body["spots"]["candidates"]["train"].is_u64(), "{body}");
        assert_eq!(body["voices"]["spot_cap"].as_u64(), Some(nd_audio::engine::SPOT_VOICES as u64));
        let (code, _) = send(&mut app, json!({"cmd": "audio", "set": {"spots": {"kazoos": 0.5}}}));
        assert_eq!(code, 400);
        let (code, _) = send(&mut app, json!({"cmd": "audio", "set": {"spots": {"horns": 1.5}}}));
        assert_eq!(code, 400);
        let (code, _) = send(&mut app, json!({"cmd": "audio", "set": {"spots": {"horns": 1.0}}}));
        assert_eq!(code, 200);
    }

    /// Run one command as the API does; (HTTP status, body).
    fn send(app: &mut App, cmd: Value) -> (u16, Value) {
        let r = app.world_mut().run_system_once(move |mut ctx: Ctx| run_one(&cmd, &mut ctx)).expect("the command runs");
        (r.status, r.body)
    }

    fn tick(app: &App) -> u64 {
        app.world().resource::<Sim>().world.clock.tick
    }

    fn start(app: &App) -> u64 {
        app.world().resource::<Sim>().saved_tick.expect("a city starts clean")
    }

    #[test]
    fn read_only_commands_leave_the_city_alone() {
        let mut app = app();
        let generation = app.world().resource::<Sim>().generation;
        for cmd in ["status", "help", "report", "list_saves"] {
            let (status, body) = send(&mut app, json!({ "cmd": cmd }));
            assert_eq!(status, 200, "{cmd}: {body}");
            assert_eq!(body["ok"], true);
        }
        assert_eq!(tick(&app), start(&app));
        assert_eq!(app.world().resource::<Sim>().generation, generation);
        let (status, body) = send(&mut app, json!({ "cmd": "no_such_command" }));
        assert_eq!(status, 400);
        assert_eq!(body["ok"], false);
    }

    #[test]
    fn mutating_commands_change_the_city() {
        let mut app = app();
        let t0 = tick(&app);
        let (status, body) = send(&mut app, json!({ "cmd": "step", "ticks": 5 }));
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["ticks"], 5);
        assert_eq!(tick(&app), t0 + 5);
        let before = app.world().resource::<Sim>().world.economy.treasury;
        let (status, _) = send(&mut app, json!({ "cmd": "grant", "amount": 1000 }));
        assert_eq!(status, 200);
        assert_eq!(app.world().resource::<Sim>().world.economy.treasury, before + 1000.0);
        // An amount that is infinite as an f32 is refused.
        let (status, _) = send(&mut app, json!({ "cmd": "grant", "amount": 1e39 }));
        assert_eq!(status, 400);
        assert!(app.world().resource::<Sim>().world.economy.treasury.is_finite());
    }

    /// [r46-boats] The look of a terminal's boats through the API: read,
    /// picked, given back to the district; nonsense changes nothing.
    #[test]
    fn a_dock_takes_the_look_picked_for_its_boats() {
        use nd_sim::landscape::{LandscapeParams, LandscapePreset};
        let mut app = app();
        let mut w = nd_sim::World::new(nd_sim::WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 8), ..default() });
        w.economy.treasury = 1_000_000.0;
        let r = &w.landscape.rivers[0];
        let p = r.points[r.points.len() / 2];
        let flow = r.flow(r.nearest(p).0);
        let bank = glam::Vec2::new(-flow.y, flow.x) * (r.width * 0.5 + 20.0);
        let dock = (-9..10).find_map(|k| w.place_port(nd_sim::PortKind::FerryTerminal, p + flow * (k as f32 * 60.0) + bank).ok()).expect("a place for a terminal");
        app.world_mut().resource_mut::<Sim>().world.replace(w);
        let dock = super::view::key_str(dock);
        let boats = |app: &mut App, look: Option<&str>| {
            let mut cmd = json!({ "cmd": "dock_boats", "building": dock });
            if let Some(l) = look {
                cmd["look"] = json!(l);
            }
            let (status, body) = send(app, cmd);
            (status, body["boats"].clone())
        };
        let own = json!({ "look": "plain", "district": "plain", "picked": null });
        assert_eq!(boats(&mut app, None), (200, own.clone()));
        let steam = json!({ "look": "steam", "district": "plain", "picked": "steam" });
        assert_eq!(boats(&mut app, Some("steam")), (200, steam.clone()));
        let (_, body) = send(&mut app, json!({ "cmd": "inspect", "building": dock }));
        assert_eq!(body["building"]["dock"]["boats"], steam, "{body}");
        assert_eq!(boats(&mut app, Some("viking")).0, 400);
        assert_eq!(boats(&mut app, None), (200, steam));
        assert_eq!(boats(&mut app, Some("district")), (200, own));
        let (status, body) = send(&mut app, json!({ "cmd": "dock_boats", "building": "999:1" }));
        assert_eq!(status, 400, "{body}");
    }

    /// [fix/review-app] `new_game` and `generate_city` need `confirm` when
    /// the city has play time no save holds, and a city that was replaced
    /// leaves no selection or tool ids behind.
    #[test]
    fn replacing_a_played_city_needs_confirm() {
        let mut app = app();
        // A city just started has nothing to lose.
        let (status, body) = send(&mut app, json!({ "cmd": "new_game", "preset": "flat" }));
        assert_eq!(status, 200, "{body}");
        // Left running empty, it still has nothing to lose.
        send(&mut app, json!({ "cmd": "step", "ticks": 30 }));
        let (status, body) = send(&mut app, json!({ "cmd": "new_game", "preset": "flat" }));
        assert_eq!(status, 200, "an untouched city: {body}");
        // Something built and run: now it does.
        send(&mut app, json!({ "cmd": "seed_demo" }));
        let t0 = tick(&app);
        send(&mut app, json!({ "cmd": "step", "ticks": 30 }));
        let generation = app.world().resource::<Sim>().generation;
        for cmd in ["new_game", "generate_city"] {
            let (status, body) = send(&mut app, json!({ "cmd": cmd }));
            assert_eq!(status, 400, "{cmd}: {body}");
            assert!(body["error"].as_str().unwrap().contains("confirm: true"), "{body}");
        }
        assert_eq!(app.world().resource::<Sim>().generation, generation, "nothing replaced");
        assert_eq!(tick(&app), t0 + 30);
        // With confirm it goes ahead; the old ids go with the old city.
        app.world_mut().resource_mut::<ToolState>().selected_gesture = Some(GestureId(3));
        let (status, body) = send(&mut app, json!({ "cmd": "new_game", "preset": "flat", "confirm": true }));
        assert_eq!(status, 200, "{body}");
        assert!(app.world().resource::<Sim>().generation > generation);
        assert_eq!(app.world().resource::<ToolState>().selected_gesture, None);
        assert_eq!(app.world().resource::<crate::city_reset::CityEpoch>().0, app.world().resource::<Sim>().generation);
    }

    /// [fix/review-app] The committee's backend is the player's to change.
    #[test]
    fn the_committee_backend_needs_the_players_leave() {
        let mut app = app();
        let (status, body) = send(&mut app, json!({ "cmd": "committee", "action": "settings", "backend": "claude" }));
        assert_eq!(status, 400, "{body}");
        let (status, body) = send(&mut app, json!({ "cmd": "committee", "action": "settings", "local_url": "http://example.invalid" }));
        assert_eq!(status, 400, "{body}");
        let (status, body) = send(&mut app, json!({ "cmd": "committee", "action": "settings", "veto_allowed": false }));
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["remote_may_switch"], false);
        app.world_mut().resource_mut::<crate::committee::CommitteeRt>().remote_may_switch = true;
        let (status, body) = send(&mut app, json!({ "cmd": "committee", "action": "settings", "backend": "mock" }));
        assert_eq!(status, 200, "{body}");
    }

    /// [r27-panes] The info panes were re-thought (rows moved into sections,
    /// raw numbers into Details, some dropped from the pane): every field
    /// `inspect` gives on a citizen, a building and a car stays, so anything
    /// the pane no longer shows is still one API call away. A field removed
    /// on purpose comes out of these lists in the same change.
    #[test]
    fn inspect_keeps_every_field_the_panes_moved_or_dropped() {
        let mut app = app();
        send(&mut app, json!({ "cmd": "seed_demo" }));
        send(&mut app, json!({ "cmd": "step", "ticks": 2880 }));
        // [r27-crossings] "wreck" is there only on a wrecked car: inspect
        // one (wreck a moving car if the run has none), not whichever car
        // comes first (which depends on the run).
        // [r29-cycling] A private car (a bus, a lorry or a siren only scrapes
        // and leaves no wreck), and another if that one drove on.
        for _ in 0..10 {
            {
                let mut sim = app.world_mut().resource_mut::<Sim>();
                let w = &mut sim.world;
                if !w.driving.wrecks.is_empty() {
                    break;
                }
                let moving = w.traffic.cars.iter().filter(|(_, c)| c.v > 3.0 && !c.crashed() && c.owned.is_some() && c.bus.is_none() && c.cargo.is_none() && !c.siren).map(|(id, _)| id).next().expect("a car on the move");
                w.traffic.crash(vec![moving], nd_sim::traffic::CrashCause::OffRoad, 30.0);
            }
            send(&mut app, json!({ "cmd": "step", "ticks": 1 }));
        }
        let (citizen, building, car) = {
            let w = &app.world().resource::<Sim>().world;
            let c = w.citizens.iter().max_by_key(|(_, c)| (c.work.is_some(), c.home.is_some())).map(|(id, _)| super::view::key_str(id)).expect("a resident");
            let b = w.buildings.iter().max_by_key(|(_, b)| b.business().is_some()).map(|(id, _)| super::view::key_str(id)).expect("a building");
            let car = w.driving.wrecks.first().map(|r| super::view::key_str(r.car));
            (c, b, car)
        };
        let car = car.expect("a wrecked car to inspect");

        let keys = |v: &Value| -> Vec<String> { v.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default() };
        let check = |what: &str, v: &Value, want: &[&str]| {
            let have = keys(v);
            let missing: Vec<&&str> = want.iter().filter(|k| !have.iter().any(|h| h == *k)).collect();
            assert!(missing.is_empty(), "{what}: inspect lost {missing:?}; it has {have:?}");
        };
        let (status, body) = send(&mut app, json!({ "cmd": "inspect", "citizen": citizen }));
        assert_eq!(status, 200, "{body}");
        check("citizen", &body["citizen"], CITIZEN_FIELDS);
        let (status, body) = send(&mut app, json!({ "cmd": "inspect", "building": building }));
        assert_eq!(status, 200, "{body}");
        check("building", &body["building"], BUILDING_FIELDS);
        let (status, body) = send(&mut app, json!({ "cmd": "inspect", "car": car }));
        assert_eq!(status, 200, "{body}");
        check("car", &body["car"], CAR_FIELDS);
    }

    /// [r27-panes] Every field `inspect` gives today (filled from a run on
    /// the demo city, 2026-12-03).
    const CITIZEN_FIELDS: &[&str] = &["activity", "age", "appearance", "arrived_day", "artist", "asleep", "bike_at", "bike_pos", "car_whereabouts", "class", "commute", "doing", "driving_truck", "favourite", "groceries", "heading", "holdings", "home", "home_name", "household", "hungry_days", "id", "income", "inside", "job_title", "life_stage", "memories", "mode", "mood", "name", "owns_bike", "owns_car", "parked_at", "personality", "places", "pos", "pose", "raised_level", "rent", "rent_stress_days", "role", "role_label", "satiety", "savings", "social", "spotlight", "stress", "thought", "travel", "vehicles", "visible", "wakefulness", "way_height", "work", "work_name"];
    const BUILDING_FIELDS: &[&str] = &["bike_racks", "block_density", "brand", "built_day", "business", "campground", "car_access", "condition", "containers", "demand_mw", "demand_now_mw", "demolition", "depot", "dilapidated", "dirt", "district", "extension", "fishing", "floors", "footfall_hour", "footfall_today", "homes", "housing", "id", "jobs", "land", "land_use", "land_value", "look", "lot", "megablock", "name", "national_park", "non_conforming", "park", "parking", "parking_office", "place", "plant", "pos", "powered", "rail", "redevelopment", "rent", "residents", "site", "split", "staff", "story", "style", "taxis_and_freight", "tenant_of", "tenants", "tier", "tow_company", "tower", "under_construction", "units", "units_vacant", "unpowered_hours_today", "use", "visitors", "wage", "what_stood_here", "workers"];
    const CAR_FIELDS: &[&str] = &["at_stop", "containers", "crew", "driver", "errand", "heading", "id", "jam", "journey", "kind", "label", "lanes", "model", "occupants", "pos", "route_lanes_left", "speed_kmh", "traffic", "trip", "why", "wreck"];

    /// [talk] A chat through the remote API: offline the stand-in answers
    /// at once from the citizen's state; the chat reads back and saves
    /// with the city; a key-shaped line is refused.
    #[test]
    fn a_citizen_talks_back_through_the_api() {
        let mut app = app();
        send(&mut app, json!({ "cmd": "seed_demo" }));
        send(&mut app, json!({ "cmd": "step", "ticks": 2880 }));
        let id = {
            let sim = app.world().resource::<Sim>();
            sim.world.citizens.iter().next().map(|(id, _)| super::view::key_str(id)).expect("a resident")
        };
        let (status, body) = send(&mut app, json!({ "cmd": "talk", "citizen": id, "text": "How do you get to work?", "memory": false }));
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["sent"], "stand_in", "{body}");
        assert_eq!(body["typing"], false);
        assert!(body["reply"].as_str().is_some_and(|r| !r.is_empty()), "{body}");
        assert_eq!(body["lines"].as_array().unwrap().len(), 2);
        assert!(body["status"].as_str().unwrap().starts_with("Offline"), "{body}");
        let (_, body) = send(&mut app, json!({ "cmd": "talk", "citizen": id }));
        assert_eq!(body["lines"].as_array().unwrap().len(), 2, "read back: {body}");
        assert!(body["sent"].is_null());
        let (status, body) = send(&mut app, json!({ "cmd": "talk", "citizen": id, "text": "here: sk-ant-abc123" }));
        assert_eq!(status, 400, "{body}");
        assert!(!body.to_string().contains("abc123"), "{body}");
        let (_, body) = send(&mut app, json!({ "cmd": "talk", "citizen": id, "clear": true }));
        assert_eq!(body["lines"].as_array().unwrap().len(), 0);
    }

    /// [ask-committee] A question through the remote API: the stand-in
    /// answers at once, one reply per seated member; `questions` reads the
    /// thread back and the digest the next meeting will read.
    #[test]
    fn the_committee_answers_a_question_through_the_api() {
        let mut app = app();
        send(&mut app, json!({ "cmd": "seed_demo" }));
        let (status, body) = send(&mut app, json!({ "cmd": "committee", "action": "ask" }));
        assert_eq!(status, 400, "a question needs words: {body}");
        let (status, body) = send(&mut app, json!({ "cmd": "committee", "action": "ask", "text": "Why are rents so high?" }));
        assert_eq!(status, 200, "{body}");
        let q = &body["question"];
        assert_eq!(q["complete"], true, "{body}");
        let asked = q["asked"].as_array().unwrap().len();
        assert!(asked > 0);
        assert_eq!(q["replies"].as_array().unwrap().len(), asked, "one reply each: {body}");
        assert!(q["replies"].as_array().unwrap().iter().any(|r| r["respond"] == true), "{body}");
        let (status, body) = send(&mut app, json!({ "cmd": "committee", "action": "questions" }));
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["undiscussed"], 1);
        assert!(body["next_meeting_digest"].as_str().unwrap().contains("Why are rents so high?"), "{body}");
        let (status, body) = send(&mut app, json!({ "cmd": "committee_meeting", "start": true, "fast_forward": true }));
        assert_eq!(status, 200, "{body}");
        // In session at the mayor's vote, or already closed if nothing was tabled.
        let m = if body["in_session"] == true { &body["meeting"] } else { &body["last"] };
        assert!(m["questions_digest"].as_str().is_some_and(|d| d.contains("Why are rents so high?")), "{body}");
        let (_, body) = send(&mut app, json!({ "cmd": "committee", "action": "questions" }));
        assert_eq!(body["undiscussed"], 0);
        assert!(body["questions"][0]["discussed"].is_u64(), "{body}");
    }

    /// [viewer] The viewer is driven and its notes kept through the API: a
    /// [r4-ramp] `tool {draw}` puts the points as clicks do: the ramp from
    /// the viaduct to the street takes both roads' heights with the dial at
    /// the deck's level, and says it is too steep and how long it must be;
    /// `add_road` lays an end given the deck's level over the street at the
    /// street's height, and warns the same.
    #[test]
    fn a_ramp_drawn_through_the_api_takes_the_roads_heights() {
        let mut app = app();
        {
            let town = crate::tools::ramp_tests::ramp_town().world.to_world();
            app.world_mut().resource_mut::<Sim>().world.replace(town);
        }
        let (s, v) = send(&mut app, json!({"cmd": "tool", "name": "road", "elevation": 12.0, "draw": [[0.0, 203.0], [0.0, 121.0]]}));
        assert_eq!(s, 200, "{v}");
        let levels: Vec<f64> = v["tool"]["point_levels"].as_array().expect("levels").iter().map(|l| l.as_f64().unwrap()).collect();
        assert!((levels[0] - 12.0).abs() < 0.5 && levels[1].abs() < 0.5, "{levels:?}");
        let (s, v) = send(&mut app, json!({"cmd": "add_road", "points": [[0.0, 203.0, 12.0], [0.0, 121.0, 12.0]]}));
        assert_eq!(s, 200, "{v}");
        let warn = v["grade_warnings"].to_string();
        assert!(warn.contains("a ramp needs 171 m for 12 m at 7%"), "{warn}");
        let id = nd_sim::GestureId(v["gesture_id"].as_u64().unwrap() as _);
        let w = &app.world().resource::<Sim>().world;
        let g = w.gesture(id).expect("the gesture");
        assert!((g.level(0) - 12.0).abs() < 0.5 && g.level(1).abs() < 0.5, "{:?}", (g.level(0), g.level(1)));
    }

    /// [r30-roads] A road drawn through the API and the same clicks in the
    /// Road tool give the same planned road (`World::plan_road`): sharp
    /// bends rounded, ends snapped onto the streets they reach, the same
    /// warnings; `hard_corners` keeps the corners as given.
    #[test]
    fn a_road_through_the_api_is_the_road_the_tool_lays() {
        let v = |x: f32, y: f32| nd_sim::Vec2::new(x, y);
        let clicks = [v(-200.0, 2.0), v(-200.0, 60.0), v(0.0, 60.0), v(0.0, 118.0)];
        // The tool: each point clicked, then Enter.
        let mut sim = crate::tools::ramp_tests::ramp_town();
        let mut t = crate::tools::ToolState::default();
        t.tool = crate::tools::Tool::Road;
        assert!(t.pick_type("Street"));
        for p in clicks {
            t.click_road_point(&sim, p, 0.0);
        }
        let planned = sim.world.plan_road(&t.draw_request(&t.points.clone(), &t.levels())).expect("planned");
        crate::tools::road::finish_road(&mut sim, &mut t);
        assert!(t.status.contains("added to project"), "{}", t.status);
        let by_tool = sim.world.effective_plan().gestures.last_key_value().map(|(_, g)| g.clone()).expect("a gesture");
        assert_eq!(by_tool, planned.gesture);
        let nd_sim::Gesture::Road { points, .. } = &by_tool else { panic!("not a road") };
        assert!(points.len() > clicks.len(), "the corners are rounded: {points:?}");
        // The API, the same points.
        let mut app = app();
        {
            let town = crate::tools::ramp_tests::ramp_town().world.to_world();
            app.world_mut().resource_mut::<Sim>().world.replace(town);
        }
        let pts: Vec<[f32; 2]> = clicks.iter().map(|p| [p.x, p.y]).collect();
        let (lf, lb, mixed) = (t.lanes_fwd, t.lanes_bwd, t.car_only_flag() == Some(false));
        assert!(mixed);
        let (s, body) = send(&mut app, json!({"cmd": "add_road", "points": pts, "lanes_fwd": lf, "lanes_bwd": lb, "use": "mixed"}));
        assert_eq!(s, 200, "{body}");
        let id = nd_sim::GestureId(body["gesture_id"].as_u64().unwrap() as _);
        let by_api = app.world().resource::<Sim>().world.gesture(id).expect("the gesture");
        assert_eq!(by_api, by_tool, "the API lays the road the tool lays");
        assert_eq!(body["grade_warnings"], json!(planned.warnings));
        // Hard corners: as given (the ends still snapped).
        let (s, body) = send(&mut app, json!({"cmd": "add_road", "points": pts, "lanes_fwd": lf, "lanes_bwd": lb, "use": "mixed", "hard_corners": true}));
        assert_eq!(s, 200, "{body}");
        let id = nd_sim::GestureId(body["gesture_id"].as_u64().unwrap() as _);
        let Some(nd_sim::Gesture::Road { points, .. }) = app.world().resource::<Sim>().world.gesture(id) else { panic!("not a road") };
        assert_eq!(points.len(), clicks.len(), "kept hard: {points:?}");
    }

    /// [r42-bridges] A road over the river: refused until its bridge is
    /// picked, by the API and by the Road tool alike (which keeps the
    /// points), with what fits and the prices; an end over the water is
    /// refused with its place; `plan` says the cost that implementing takes.
    #[test]
    fn a_road_over_water_needs_its_bridge_picked() {
        use nd_sim::landscape::{LandscapeParams, LandscapePreset};
        let town = || nd_sim::World::new(nd_sim::WorldConfig { landscape: LandscapeParams::preset(LandscapePreset::RiverValley, 3), ..Default::default() });
        let mut app = app();
        let w = town();
        let r = &w.landscape.rivers[0];
        let p = *r.points.iter().min_by(|a, b| a.y.abs().total_cmp(&b.y.abs())).unwrap();
        let n = r.flow(r.nearest(p).0).perp();
        let (a, b) = (p + n * 160.0, p - n * 160.0);
        app.world_mut().resource_mut::<Sim>().world.replace(w);
        let pts = json!([[a.x, a.y], [b.x, b.y]]);
        let (s, v) = send(&mut app, json!({"cmd": "add_road", "points": pts, "snap": false}));
        assert_eq!(s, 400, "{v}");
        assert!(v["error"].as_str().is_some_and(|e| e.contains("pick its bridge first") && e.contains("send bridge: one of girder")), "{v}");
        let (s, v) = send(&mut app, json!({"cmd": "add_road", "points": pts, "snap": false, "check": true}));
        assert_eq!(s, 200, "{v}");
        let kinds = v["bridges"].as_array().expect("offers");
        assert_eq!(kinds.len(), nd_sim::bridges::BridgeKind::ALL.len());
        assert!(kinds.iter().any(|k| k["kind"] == "girder" && k["fits"] == true && k["price"].as_f64().unwrap() > 0.0), "{v}");
        assert!(kinds.iter().any(|k| k["kind"] == "suspension" && k["fits"] == false && k["why"].is_string()), "{v}");
        let (s, v) = send(&mut app, json!({"cmd": "add_road", "points": [[a.x, a.y], [p.x, p.y]], "snap": false, "bridge": "girder"}));
        assert_eq!(s, 400, "{v}");
        assert!(v["error"].as_str().is_some_and(|e| e.contains("cannot end over the water")), "{v}");
        let (s, v) = send(&mut app, json!({"cmd": "add_road", "points": pts, "snap": false, "bridge": "girder"}));
        assert_eq!(s, 200, "{v}");
        assert_eq!(v["bridge"], "girder");
        let id = v["gesture_id"].as_u64().unwrap();
        // Another kind while it is only planned.
        let (s, v) = send(&mut app, json!({"cmd": "bridge", "gesture": id, "kind": "truss"}));
        assert_eq!(s, 200, "{v}");
        assert_eq!(v["picked"], "truss");
        let (_, plan) = send(&mut app, json!({"cmd": "plan"}));
        let (cost, had) = (plan["cost"]["total"].as_f64().unwrap(), plan["cost"]["treasury"].as_f64().unwrap());
        assert!(cost > 1000.0 && plan["will_refuse"].is_null() && plan["bridges"][0]["picked"] == "truss", "{plan}");
        let (s, v) = send(&mut app, json!({"cmd": "project", "action": "implement"}));
        assert!(s == 200 && v["did"] == true, "{v}");
        let left = app.world().resource::<Sim>().world.economy.treasury as f64;
        assert!((had - left - cost).abs() < 2.0, "charged {} of {cost}", had - left);
        let (s, v) = send(&mut app, json!({"cmd": "bridge", "gesture": id, "kind": "girder"}));
        assert_eq!(s, 400, "a bridge that stands keeps its kind: {v}");
        // Walk mode set down out on its deck stays there, eyes above it.
        {
            let w = &app.world().resource::<Sim>().world;
            let mid = w.bridges.spans.iter().find(|s| s.way == Some(id)).unwrap().crossing.middle;
            let (at, yaw) = crate::camera::walk_start(w, mid);
            assert!(at == mid && (nd_sim::Vec2::new(yaw.sin(), yaw.cos()).dot((b - a).normalize()).abs() > 0.99), "{at} for {mid}, {yaw}");
            assert!(crate::camera::walk_eye_at(w, at) > w.surface_height(at) + 1.0);
        }
        // The Road tool: the same refusal, the points kept, then built.
        let mut sim = crate::tools::ramp_tests::ramp_town();
        sim.world.replace(town());
        let mut t = crate::tools::ToolState::default();
        t.tool = crate::tools::Tool::Road;
        assert!(t.pick_type("Street"));
        for q in [a, b] {
            t.click_road_point(&sim, q, 0.0);
        }
        crate::tools::road::finish_road(&mut sim, &mut t);
        assert!(t.status.contains("pick its bridge first") && t.points.len() == 2 && sim.world.effective_plan().gestures.len() == town().master.gestures.len(), "{}", t.status);
        assert!(t.offer.as_ref().is_some_and(|o| o.wants_bridge && !o.bridges.is_empty()));
        t.bridge = Some(nd_sim::bridges::BridgeKind::Girder);
        crate::tools::road::finish_road(&mut sim, &mut t);
        assert!(t.status.contains("added to project") && t.status.contains("a girder bridge"), "{}", t.status);
        // The next road over water is asked for its own, whether the last
        // one was laid or given up with its bridge picked.
        let lift = n.perp() * 60.0;
        for give_up in [false, true] {
            if give_up {
                t.bridge = Some(nd_sim::bridges::BridgeKind::Truss);
                t.points.clear();
                t.tool = crate::tools::Tool::Inspect;
                t.tool = crate::tools::Tool::Road;
            }
            for q in [a + lift, b + lift] {
                t.click_road_point(&sim, q, 0.0);
            }
            crate::tools::road::finish_road(&mut sim, &mut t);
            assert!(t.bridge.is_none() && t.status.contains("pick its bridge first") && t.points.len() == 2, "given up {give_up}: {}", t.status);
        }
    }

    /// city building and a catalogue style are picked, a note is left on
    /// each, answered and resolved, and the lists say so.
    #[test]
    fn the_building_viewer_and_its_notes_through_the_api() {
        let mut app = app();
        send(&mut app, json!({ "cmd": "seed_demo" }));
        send(&mut app, json!({ "cmd": "step", "ticks": 1440 }));
        let (status, body) = send(&mut app, json!({ "cmd": "viewer", "action": "list", "limit": 5 }));
        assert_eq!(status, 200, "{body}");
        assert!(body["total"].as_u64().unwrap() > 0, "{body}");
        let id = body["rows"][0]["id"].as_str().unwrap().to_string();
        let (status, body) = send(&mut app, json!({ "cmd": "viewer", "action": "open", "building": id, "light": "night", "lights": false }));
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["open"], true);
        assert_eq!(body["subject"]["id"], id);
        assert_eq!(body["view"]["night"], true);
        assert_eq!(body["view"]["lights"], false);
        // The catalogue: every style, found by label, its variants in range.
        let (_, body) = send(&mut app, json!({ "cmd": "viewer", "style": "pencil tower", "variant": 2 }));
        assert_eq!(body["source"], "catalogue");
        assert_eq!(body["subject"]["style"], "PencilTower");
        assert_eq!(body["catalogue_styles"].as_u64().unwrap() as usize, nd_procgen::Style::ALL.len());
        let (status, _) = send(&mut app, json!({ "cmd": "viewer", "variant": 999 }));
        assert_eq!(status, 400);
        let (status, _) = send(&mut app, json!({ "cmd": "viewer", "style": "no such style" }));
        assert_eq!(status, 400);
        let (_, body) = send(&mut app, json!({ "cmd": "viewer", "action": "list", "filter": { "group": "Malls" } }));
        assert_eq!(body["total"], 3, "{body}");
        // Notes: one on the building, one on the style.
        let (status, body) = send(&mut app, json!({ "cmd": "building_notes", "action": "set", "building": id, "text": "roof too flat", "by": "player" }));
        assert_eq!(status, 200, "{body}");
        let a = body["note"]["id"].as_u64().unwrap();
        assert_eq!(body["note"]["target"]["kind"], "building");
        let (_, body) = send(&mut app, json!({ "cmd": "building_notes", "action": "set", "style": "PencilTower", "text": "more neon" }));
        let b = body["note"]["id"].as_u64().unwrap();
        let (status, _) = send(&mut app, json!({ "cmd": "building_notes", "action": "set", "text": "about nothing" }));
        assert_eq!(status, 400, "a new note needs a building or a style");
        let (_, body) = send(&mut app, json!({ "cmd": "building_notes" }));
        assert_eq!(body["open"], 2);
        assert_eq!(body["notes"][0]["in_this_city"], true);
        let (_, body) = send(&mut app, json!({ "cmd": "building_notes", "action": "resolve", "id": b, "text": "added strips" }));
        assert_eq!(body["note"]["status"], "resolved");
        assert_eq!(body["note"]["replies"][0]["text"], "added strips");
        let (_, body) = send(&mut app, json!({ "cmd": "building_notes", "style": "pencil tower", "status": "all" }));
        assert_eq!(body["notes"].as_array().unwrap().len(), 1);
        // The viewer shows the notes on what it shows.
        let (_, body) = send(&mut app, json!({ "cmd": "viewer", "building": id }));
        assert_eq!(body["notes"][0]["id"].as_u64(), Some(a));
        let (_, body) = send(&mut app, json!({ "cmd": "building_notes", "action": "delete", "id": a }));
        assert_eq!(body["deleted"].as_u64(), Some(a));
        let (_, body) = send(&mut app, json!({ "cmd": "building_notes" }));
        assert_eq!(body["open"], 0);
    }

    /// Names and aliases are unique across the registry.
    #[test]
    fn names_and_aliases_are_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for c in COMMANDS {
            for n in std::iter::once(c.name).chain(c.aliases.iter().copied()) {
                assert!(seen.insert(n), "{n} is named twice");
                assert!(!n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'), "{n:?} is not a command name");
            }
        }
        assert!(seen.len() > 100, "{}", seen.len());
    }

    /// Every command documents its fields, but for the few that take none.
    #[test]
    fn every_command_has_help() {
        let bare: Vec<&str> = COMMANDS.iter().filter(|c| c.help.is_empty()).map(|c| c.name).collect();
        assert_eq!(bare, ["help", "status", "seed_demo", "plan"], "commands with no help");
        // A field may go without text (`tool`'s `curved`), but not both.
        for c in COMMANDS {
            for (field, text) in c.help {
                assert!(!field.is_empty() || !text.is_empty(), "{} has an empty help row", c.name);
            }
        }
    }

    /// Every command that can replace the city refuses to without
    /// `confirm` once the city has play time no save holds.
    #[test]
    fn replacing_commands_refuse_without_confirm() {
        let mut app = app();
        send(&mut app, json!({ "cmd": "seed_demo" }));
        send(&mut app, json!({ "cmd": "step", "ticks": 30 }));
        let generation = app.world().resource::<Sim>().generation;
        let replacing: Vec<&str> = COMMANDS.iter().filter(|c| matches!(c.effect, Effect::Replace(_))).map(|c| c.name).collect();
        assert_eq!(replacing, ["game_history", "load", "new_game", "generate_city"]);
        for c in COMMANDS.iter().filter(|c| matches!(c.effect, Effect::Replace(_))) {
            let cmd = match c.name {
                "load" => json!({ "cmd": "load", "path": "saves/none.ron" }),
                // Revert needs an entry of this game's history on disk;
                // the check names the city's day in its refusal.
                "game_history" => {
                    let Effect::Replace(check) = c.effect else { unreachable!() };
                    let ok = app.world_mut().run_system_once(move |ctx: Ctx| matches!(check(&json!({ "cmd": "game_history" }), &ctx), Ok(Replaces::No))).expect("runs");
                    assert!(ok, "listing the history replaces nothing");
                    continue;
                }
                n => json!({ "cmd": n }),
            };
            let (status, body) = send(&mut app, cmd.clone());
            assert_eq!(status, 400, "{cmd}: {body}");
            assert!(body["error"].as_str().unwrap().contains("send confirm: true"), "{body}");
        }
        assert_eq!(app.world().resource::<Sim>().generation, generation, "nothing replaced");
    }

    /// `help` lists exactly the registry: every command under its name,
    /// every alias pointing at its command.
    #[test]
    fn help_matches_the_registry() {
        let mut app = app();
        let (_, body) = send(&mut app, json!({ "cmd": "help" }));
        let listed: Vec<&String> = body["commands"].as_object().expect("commands").keys().collect();
        let mut names: Vec<&str> = COMMANDS.iter().map(|c| c.name).collect();
        names.sort_unstable();
        assert_eq!(listed, names);
        let aliases = body["aliases"].as_object().expect("aliases");
        assert_eq!(aliases.len(), COMMANDS.iter().map(|c| c.aliases.len()).sum::<usize>());
        for (a, c) in aliases {
            assert_eq!(lookup(a).map(|x| x.name), c.as_str(), "alias {a}");
        }
    }

    /// [r16-docs] Doc guard: `docs/REMOTE.md` documents every command
    /// `help` lists (its name in backticks, as `name`, `name {...}` or
    /// `name field`, or as a `###` heading), and its "Other names"
    /// paragraph lists exactly the registry's aliases, each under its
    /// command. Round 13 found 9 commands and 27 aliases missing from it.
    #[test]
    fn remote_md_documents_every_command_and_alias() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/REMOTE.md");
        // [r16-tidy] Escapes, not literal line breaks: git turns a literal CR
        // into nothing on commit, and a checkout with autocrlf has CRLF.
        let doc = std::fs::read_to_string(&path).expect("docs/REMOTE.md").replace("\r\n", "\n");
        let documented = |n: &str| {
            [format!("`{n}`"), format!("`{n} "), format!("`{n}{{")].iter().any(|p| doc.contains(p.as_str()))
                || doc.lines().any(|l| l.starts_with('#') && l.trim_start_matches('#').split_whitespace().next() == Some(n))
        };
        let missing: Vec<&str> = COMMANDS.iter().map(|c| c.name).filter(|n| !documented(n)).collect();
        assert!(missing.is_empty(), "commands missing from docs/REMOTE.md: {missing:?}");
        // The "Other names" paragraph: `command` (`alias`, `alias`); ...
        let start = doc.find("**Other names.**").expect("REMOTE.md has an \"Other names\" paragraph");
        let para = &doc[start..start + doc[start..].find("

").unwrap_or(doc.len() - start)];
        let mut listed: Vec<(String, String)> = Vec::new();
        for entry in para.split(';') {
            let Some(open) = entry.rfind(" (") else { continue };
            let Some(cmd) = entry[..open].rsplit('`').nth(1) else { continue };
            for alias in entry[open..].split('`').skip(1).step_by(2) {
                listed.push((alias.to_string(), cmd.to_string()));
            }
        }
        listed.sort();
        let mut want: Vec<(String, String)> = COMMANDS.iter().flat_map(|c| c.aliases.iter().map(|a| (a.to_string(), c.name.to_string()))).collect();
        want.sort();
        let extra: Vec<_> = listed.iter().filter(|x| !want.contains(x)).collect();
        let absent: Vec<_> = want.iter().filter(|x| !listed.contains(x)).collect();
        assert!(extra.is_empty() && absent.is_empty(), "REMOTE.md \"Other names\" vs the registry (alias, command): not in the registry {extra:?}; missing from the docs {absent:?}");
    }

    /// [photo] `photo_mode` sets, toggles and reports the flag the UI's
    /// drawing reads; a bad `size` is refused and changes nothing; with no
    /// window (as here) the reply's `window` is null.
    #[test]
    fn photo_mode_sets_and_toggles() {
        let mut app = app();
        let (status, body) = send(&mut app, json!({ "cmd": "photo_mode", "on": true }));
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["photo_mode"], true);
        assert!(body["window"].is_null(), "{body}");
        assert!(app.world().resource::<UiFlags>().photo_mode);
        let (_, body) = send(&mut app, json!({ "cmd": "photo" }));
        assert_eq!(body["photo_mode"], false, "no `on`: toggles");
        let (status, _) = send(&mut app, json!({ "cmd": "photo_mode", "on": true, "size": [10, 10] }));
        assert_eq!(status, 400);
        assert!(!app.world().resource::<UiFlags>().photo_mode, "a refused command changes nothing");
        let (_, body) = send(&mut app, json!({ "cmd": "status" }));
        assert_eq!(body["photo_mode"], false);
    }

    /// [r16-crash] Every command, fed ids that name nothing and values of
    /// the wrong kind, answers (an error or a reply) without panicking:
    /// a panic would still be contained, but it shows up here as an
    /// "internal error" reply. Nor does a wild value send one off for ages.
    /// Commands that write files, cost money, replace the city or run the
    /// clock are left out.
    #[test]
    fn bad_ids_and_values_never_panic_a_command() {
        const SLOW: f32 = 4.0;
        let mut app = app();
        let (status, body) = send(&mut app, json!({ "cmd": "seed_demo" }));
        assert_eq!(status, 200, "{body}");
        send(&mut app, json!({ "cmd": "step", "ticks": 90 }));
        // Clock runners: a huge count is a long wait, not a crash.
        let skip = ["step", "run_to", "seed_demo", "build_now", "walk_to"];
        let ids = ["id", "building", "citizen", "car", "lane", "lot", "road", "route", "line", "unit", "incident", "district", "park", "gesture", "household", "train", "station", "stop", "node", "segment", "box", "depot", "project", "corp", "owner"];
        let bad = [json!(999_999), json!(-1), json!(u64::MAX), json!("nonsense"), json!(1.5e30), json!([1, 2]), json!({ "x": 1 }), json!(null), json!(true)];
        let t = std::time::Instant::now();
        let (mut sent, mut panicked, mut slow) = (0, Vec::new(), Vec::new());
        let trace = std::env::var_os("ND_TRACE_FUZZ").is_some();
        for c in COMMANDS {
            if matches!(c.effect, Effect::Files | Effect::Paid | Effect::Replace(_)) || skip.contains(&c.name) {
                continue;
            }
            let fields: Vec<&str> = c.help.iter().map(|&(f, _)| f).filter(|f| *f != "note").collect();
            for v in &bad {
                let mut tries = vec![json!({ "cmd": c.name, "id": v })];
                for f in &fields {
                    tries.push(json!({ "cmd": c.name, *f: v }));
                }
                // Every id-like field at once (and the command's own).
                let mut all = json!({ "cmd": c.name });
                for f in ids.iter().chain(fields.iter()) {
                    all[*f] = v.clone();
                }
                tries.push(all);
                for cmd in tries {
                    let at = std::time::Instant::now();
                    if trace {
                        eprintln!("-> {cmd}");
                    }
                    let (_, body) = send(&mut app, cmd.clone());
                    sent += 1;
                    // (The fastest of three: beside other work on the machine
                    // any one call can take long.)
                    let mut took = at.elapsed().as_secs_f32();
                    for _ in 0..2 {
                        if took > SLOW {
                            let at = std::time::Instant::now();
                            send(&mut app, cmd.clone());
                            took = took.min(at.elapsed().as_secs_f32());
                        }
                    }
                    if took > SLOW {
                        slow.push(format!("{cmd}: {took:.1} s"));
                    }
                    if body["error"].as_str().is_some_and(|e| e.starts_with(INTERNAL)) {
                        panicked.push(format!("{cmd} -> {}", body["error"]));
                    }
                }
            }
        }
        assert!(panicked.is_empty(), "{} of {sent} calls panicked:
{}", panicked.len(), panicked.join("
"));
        assert!(slow.is_empty(), "calls that took over {SLOW} s:
{}", slow.join("
"));
        assert!(sent > 1000, "{sent}");
        eprintln!("{sent} bad calls in {:.1} s", t.elapsed().as_secs_f32());
        // The city still runs.
        let (status, body) = send(&mut app, json!({ "cmd": "step", "ticks": 30 }));
        assert_eq!(status, 200, "{body}");
    }

    /// [r16-crash] A command that panics is contained: the caller gets an
    /// error that says so and the app carries on.
    #[test]
    fn a_panicking_command_is_an_error_not_a_crash() {
        let mut app = app();
        crate::sim_thread::plant_failure(4_000_000_007, true);
        app.world_mut().resource_mut::<Sim>().world.clock.tick = 4_000_000_000;
        let (status, body) = send(&mut app, json!({ "cmd": "step", "ticks": 20 }));
        crate::sim_thread::plant_failure(4_000_000_007, false);
        // `step` stops at the failed tick; the sim pauses and says why.
        assert_eq!(status, 200, "{body}");
        assert!(body["stopped"].as_str().is_some_and(|s| s.contains("tick failed")), "{body}");
        assert_eq!(body["ticks"], 7, "{body}");
        let sim = app.world().resource::<Sim>();
        assert!(sim.paused);
        assert!(sim.fault.as_deref().is_some_and(|f| f.contains("planted failure")), "{:?}", sim.fault);
        let (status, body) = send(&mut app, json!({ "cmd": "status" }));
        assert_eq!(status, 200, "{body}");
        assert!(body["sim_fault"].as_str().is_some_and(|f| f.contains("planted")), "{body}");
        // A load of a damaged save is refused and the city stays.
        let generation = app.world().resource::<Sim>().generation;
        let dir = std::env::temp_dir().join(format!("nd_r16crash_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("broken.ron");
        let text = app.world().resource::<Sim>().world.to_save_ron().expect("serialises");
        std::fs::write(&path, &text[..text.len() / 2]).unwrap();
        let r = crate::sim::read_city(&path).map(|w| app.world_mut().resource_mut::<Sim>().take_city(w, &path));
        assert!(r.is_err(), "a truncated save is refused");
        assert_eq!(app.world().resource::<Sim>().generation, generation, "the city running stays");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
