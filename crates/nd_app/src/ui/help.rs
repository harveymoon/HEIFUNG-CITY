//! The long help copy, in one place, so the HUD code reads as layout and
//! the bindings are documented where they can be checked against the input
//! systems in one glance. The Help window shows most of it.

use crate::tools::Tool;

/// [r5-drive] Drive mode's keys (the HUD and the top bar show them).
pub const CAMERA_DRIVE: &str = "W/↑ throttle · S/↓ brake, then reverse · A D or ←→ steer · Space handbrake · H horn · Q/E look left/right · R/F look up/down · C look behind · . , zoom · V bonnet view · L lane assist · right-drag looks round · Esc or Tab: back to Orbit here";
pub const CAMERA_WALK: &str = "Mouse to look (or drag to look: Settings, and by itself over a remote desktop), WASD or arrows to walk, Shift to run, Q/E turn, R/F or Home/End look up and down, Tab or Esc to return.";
/// [laptop-nav] Navigating with a touchpad, keys only, or over a remote desktop.
pub const CAMERA_LAPTOP: &str = "Inspect tool: left-drag on the map pans (a click without dragging still selects) · Alt+left-drag turns and tilts, Shift+left-drag pans, in every tool · two-finger scroll pans, pinch or Ctrl+scroll zooms (Settings: make scroll zoom instead) · keys: WASD or arrows pan, Q/E turn, Home/End or Shift+W/S tilt, . and , (or [ ] and Page Up/Down outside the Road tool) zoom · the on-screen pad at the bottom left does all of it with left clicks (hold to keep going; the compass faces north). Drags follow the pointer, so a remote desktop works the same.";
pub const CAMERA_ORBIT: &str = "Right-drag (or Alt+left-drag) rotate and tilt · middle-drag, shift-drag or (Inspect tool) left-drag pan · wheel, pinch or [ ] zoom ([ ] raise and lower the road while the Road tool draws; . and , zoom always) · WASD pan, Q/E turn, Home/End tilt · Tab walks the street · Shift+Tab drives a car · F6 busiest junction · F7/Shift+F8/F9 a low/middle/high tier building · F8 Flag for Claude · F11 a power plant · F12 a park · F5 a station or yard · F10 photo mode (hides the UI)";
pub const HOTKEYS: &str = "Space pause · - / = speed · Ctrl+Z / Ctrl+Y undo and redo · Ctrl+Enter implement · J City Data · Esc clears points and the selection (or closes City Data) · Backspace drops the last point or stop · Delete removes the hovered point or stop · O zoning layer · V land value · L heat layers · K land and resource layers (farmland, oil, geothermal, best place for each industry) · M metro (lines and stations) · P pedestrian network · H drone heat vision · G seeds the demo on an empty map";
pub const TOOL_KEYS: &str = "Tools by digit 1–9 or by letter I R Z B N T Y (Edit has no letter: Q and E turn the camera). The building ones (2 Road, 3 Zone, 6 Buildings, 7 Transit, 8 Rail, 9 Districts) open the Build window at their section.";

pub const WINDOWS: &str = "City Data (top bar, or J) fills the screen with every report on the city: City, Economy, Market, People and Services, each with its sub-tabs; Esc closes it, and clicking the treasury, population or power figure in the top bar opens its page. Committee opens your AI committee. The other buttons open the tool windows (Demand, Lines, View, Alerts, Saves, Settings, Help) and the New game wizard; the More menu holds what the bar has no room for and the developer windows (the building Viewer, Dev). Drag the windows anywhere, they remember where they were. The Inspect tool opens the inspector on a building or car and the person pane on a citizen.";

/// The one-line hint under each tool's controls.
pub const TOOL_HINTS: [(Tool, &str); 9] = [
    (Tool::Road, "Click to place points; ends dropped near a road snap onto it and make a junction (white ring). Curved roads bend through every point; Circle takes a click for the centre and one for the edge. A one-way road of one lane is a highway ramp: joining a road it is a yield merge with no signals. Any road 5 m or more down is a tunnel. Over water you pick the bridge first (the pane shows what fits and the price); no road may end over water. A path dropped by a street ends on its pavement. Enter or right-click adds the road, Backspace undoes a point."),
    (Tool::Zone, "Polygon: click corners around a road, Enter or right-click to add to the project; every parcel whose centre it holds takes the use. Ctrl-click inside an existing zone to repaint it. Zones drawn over older ones take the ground."),
    (Tool::Edit, "Click a road to select it for upgrading (its card, with traffic and wear, opens beside). Hover a junction or a crosswalk and press the \"Edit intersection\" button beside it for the Intersection editor (lane arrows on the road, signals, protected left, push buttons and footbridges). Drag a control point to move it; click one and Page Up / Page Down set its height (a junction's with all its roads). Insert a point: drag the picked road's line (away from its points) and a point is added there and follows the pointer; or Shift-click a road or zone edge. Delete removes the hovered point."),
    (Tool::Bulldoze, "Bulldoze works by piece: click a road to mark the piece under the pointer for removal (junction to junction; the rest of the road stays; the box by the pointer says how long). A road with no junction along it goes whole only on a second click; tick Whole road in the tool's pane to take a whole road in one click. Click a zone to mark it. Click one of the city's own buildings (a plant, service, depot, station entrance, city parking; outlined red) to bulldoze it at once: its ground goes back to whatever the zoning plan has there. Clean up ground (in the tool's pane) sends a crew to dig out contaminated land."),
    (Tool::Inspect, "Click a glowing citizen, a car, a delivery robot, a building, or a road (its traffic, wear and Repair now). Hover a parcel for a quick read-out; a selected person opens the person pane, where the star keeps them in City Data's People, Favourites (gold in the city) and their home and work pins select those buildings. Follow keeps the camera on them, low behind them with whatever is in the way cut away (right-drag or Q/E looks round, the wheel zooms; F: the high view; Tab: their point of view; Esc stops); Zoom to flies there."),
    (Tool::Transit, "Click a street to start a new line: each street clicked adds the next stop in order (the side you click is the side buses serve); Shift+click inserts a stop where it belongs along the loop, as clicks do when editing a line later. Drag a stop to move it, right-click or Delete removes it, click another line's stop to stop there too. Enter, Esc or Finish editing line ends it. Click a stop when not editing to pick its line; the Lines window's Edit line edits it."),
    (Tool::Rail, "Nothing runs until both connectors are joined: track from its rail stub to the line (a trunk already crosses the map to the south) and a road from its street stub to the city. Unjoined stubs show red. Track is laid with the Build window's Rail, Track."),
    (Tool::District, super::districts::TOOL_HINT),
    (Tool::Buildings, "Pick an item in the Build window, then click any lot or unzoned ground along a road: no zoning needed (rail pieces go anywhere). On unzoned ground a lot is made for it, joining neighbouring parcels if one is too small. Its ground leaves the zone it was in and becomes city ground (Civic), so nothing grows there and the zone tools leave it alone until you bulldoze it. Whatever grew there is bought out and pulled down; another city building must be bulldozed first; parks are kept. Green outline: it fits (the panel says what it does to the zoning); the blue ring is the coverage radius by road."),
];

/// [r19-ui] The Inspect tool's line under the toolbar (the full text is its hover).
pub const INSPECT_SHORT: &str = "Click a person, vehicle, building or road to see it; hover a parcel for a quick read-out. Hover here for more.";

/// [r19-ui2] (UI-19) The other tools' one line under the toolbar, as Inspect's
/// (the full `TOOL_HINTS` text is its hover and the tool button's).
pub const TOOL_SHORT: [(Tool, &str); 4] = [
    (Tool::Road, "Click points to draw a road; Enter or right-click adds it, Backspace undoes a point. Hover here for more."),
    (Tool::Bulldoze, "Bulldoze works by piece: click a road to mark the piece between its junctions (Whole road for all of it), a zone, or a city building to bulldoze it now. Hover here for more."),
    (Tool::Buildings, "Pick an item in the Build window, then click a lot or unzoned ground by a road. Hover here for more."),
    (Tool::Transit, "Click streets to add stops in order; drag a stop to move it, right-click removes it, Enter ends. Hover here for more."),
];

/// The one-line hint of `tool` (its full hint when it has no short one).
pub fn tool_short(tool: Tool) -> &'static str {
    TOOL_SHORT.iter().find(|(t, _)| *t == tool).map_or_else(|| tool_hint(tool), |(_, h)| h)
}

pub fn tool_hint(tool: Tool) -> &'static str {
    TOOL_HINTS.iter().find(|(t, _)| *t == tool).map_or("", |(_, h)| h)
}

/// [interchange] The Road tool's Interchange preset.
pub const ROAD_INTERCHANGE: &str = "A diamond interchange in two clicks: click one side of the highway, then the other, where the cross street should run. The street passes under the highway (lifted over it on a short deck), and each carriageway gets an off-ramp leaving it 150 m before and an on-ramp joining it 150 m after, meeting the street at one signalled junction per side, 55 m out. Drawn along a street already under the highway, it keeps the street and adds the ramps. The hologram shows exactly what will be built; if it would cross another road, a red pin marks the spot and says why. The lanes set are the cross street's. Ctrl+Z undoes, Ctrl+Enter builds.";

/// [r19-hills] The Road pane's line on hills.
pub const ROAD_HILLS: &str = "Hills: a local street climbs 25%, an avenue 11%, a highway 7%, a path 60% in steps; steeper, the pane offers a way up with hairpins or a tunnel (click the gold line), or use the Topology aware method.";

/// The Road tool's roundabout preset.
pub const ROAD_ROUNDABOUT: &str = "Hover to see the roundabout land: the ring, where roads are cut back and joined (dots), the road it takes up (dashed red) and the buildings that would come down (red lots). Click to stamp it into the project; it snaps onto a junction (whose signals go) or a road. Ctrl+wheel or the slider sizes it, 24 to 240 m across. The middle stays open land to zone, build or draw roads in (they join the ring), even another roundabout. Traffic goes round anticlockwise; entering cars give way to the ring. On two lanes the first exit is taken from the outer lane, later exits and U-turns from the inner, and inner-lane cars give way to the outer as they leave. From 50 m across a new ring has two lanes unless you pick. Click an existing ring's island with another lane count to widen it (the outer edge stays, the island gives the room). Ctrl+Z undoes, Ctrl+Enter builds.";
pub const ROAD_PATH: &str = "Path: 3 m wide, for walkers and bikes only. Cars never use it; it joins streets at junctions and crosses them with a zebra.";
pub const ROAD_RAIL: &str = "Rail: single track. Ends snap to other track only, so branch off the trunk line that already crosses the map; crossing a street makes a level crossing. Stations and freight yards go beside the track (Build window, Rail).";
pub const ZONE_BRUSH: &str = "Parcels are cut along every road already; drag over them to give them the selected use (Shift+drag erases to unzoned; right-drag turns the camera). Only parcels the use may go on take it: parks anywhere, homes on a street or path, the rest on a street; backland with no way in takes any use and waits as a meadow until the business or block in front buys it to grow (a wing, a yard, a terrace, a garden). One stroke is one undo.";
pub const ZONE_MARQUEE: &str = "Drag a box: on release every parcel whose centre is inside takes the selected use (Shift+drag erases). Parcels that refuse the use keep theirs.";
pub const PROJECTS: &str = "Several projects can be planned side by side: the active one is edited and drawn bright, the others are drawn dim (Show others). Implement builds one at a time; where two projects change the same road or parcels, the one implemented later wins and you are warned.";
/// [r19-hills] The Edit tool's point height.
pub const EDIT_POINT_HEIGHT: &str = "Each point has its own height: the road is graded straight between its points, so only the legs either side change. Raise the middle point of a two-leg road to join roads at different heights.";
pub const EDIT_ZONE_SELECTED: &str = "Selected a zone; use the Zone tool with Ctrl-click to repaint it.";
pub const TRANSIT_DEPOT: &str = "Click a lot or unzoned ground by a street (not a park). Buses park here overnight and leave at 05:30; each bus costs its upkeep per day and riders pay a fare.";
pub const PROJECT_NONE: &str = "No active project. Drawing, painting or bulldozing starts one.";
pub const SEED_EXISTING: &str = "The map already has buildings: the demo is laid out blind over the centre and implements at once (no undo).";
pub const SAVES: &str = "Save as writes saves/<name>.ron with a map picture of the city (saves/<name>.png) and its day and population; Save writes saves/city.ron (always the latest) and a dated slot, the newest eight kept. The title screen at startup shows each game as a card (the last played first and largest); pick one to see its saves (quick saves, the autosave, its history), then Load. Saves are compressed and live in the game's home folder (%APPDATA%\\HEIFUNG_CITY on Windows; Settings shows where). The autosave runs at the start of each day and every few minutes of play or building (Settings), keeping the last few as autosave.1.ron and on; a crash writes a rescue save. The title screen renames and deletes saves and whole cities (it asks first). Esc with nothing selected opens the menu (Resume, Save, Load, Title, Settings, Quit); quitting with unsaved changes asks first. Load on a running city asks first, then comes up paused with the tools reset.";
pub const ASSETS_RELOAD: &str = "assets/palette.ron and assets/rules/buildings.ron hot-reload while running.";

// [r25-buildtext] What each plant, service and landmark is and does lives
// in `super::build_text` (the Build window's table of texts).

/// "10:00-19:00", "all hours".
pub fn hours_label(h: nd_sim::Hours) -> String {
    if h.always() {
        "all hours".into()
    } else {
        format!("{:02}:00-{:02}:00", h.open, h.close)
    }
}
