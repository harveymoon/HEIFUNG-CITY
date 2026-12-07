//! [plot-hover] The plot under the pointer while placing: a crisp outline
//! on the ground and a wall of light rising from it, fading out with
//! height, green where a click would build and red where it would be
//! refused, with the sim's verdict in the cursor box ([r24-cursor]
//! `ui::cursor_info`: one box beside the pointer for every system).
//!
//! Used by the Buildings tool (anything that goes on a lot), the Zone
//! tool's brush and marquee (the parcel being painted) and the Bulldoze
//! tool's ground clean-up (the circle dug out, its cost and days, from
//! `World::cleanup_quote`). The verdict and
//! the outline come from one adapter, [`hover_site`], which asks the sim
//! (for the Buildings tool the tool's own verdict, `ToolState::build_here`
//! from `tools::buildings`, as the click and the Build window's "Here:"
//! line read it; `World::parcel_refusal` for zoning) and never applies
//! rules of its own. The mesh is rebuilt only when the site, its verdict or
//! the wall's size step changes; the pulse is the material's alpha.
//!
//! The remote API stands in for the pointer with `tool {cursor: [x, y]}`
//! (also `hover`): it holds until the real pointer moves over the map.

use super::*;
use crate::overlay::mesh::{MeshOverlay, OverlayCx, OverlayMat, Pieces, Wanted};
use crate::overlay::shapes::push_vertex;
use bevy::ecs::system::SystemParamItem;
use crate::tools::{Tool, ToolState, ZoneMode};
use crate::ui::cursor_info::{submit, CursorInfo, Line, Priority};

#[derive(Component, Default)]
pub struct PlotHoverTag;

/// A site the pointer is over and what a click there would do.
#[derive(Clone, Debug, PartialEq)]
pub struct HoverSite {
    /// The ground the click would take, as a closed polygon (first point not repeated).
    pub outline: Vec<SVec2>,
    /// `Ok(note)` when a click would succeed, `Err(why)` when it would be refused.
    pub verdict: Result<String, String>,
    /// The Zone tool's parcel (a lower wall, and a label only on refusal).
    pub zone: bool,
    /// [dirty-industry] A warning on a site that would go ahead: homes or
    /// farms painted next to dirty industry (shown even for a zone).
    pub warning: Option<String>,
    /// [dirty-industry] A ground clean-up, not a building: the label says
    /// "Can't clean up" on a refusal.
    pub cleanup: bool,
}

/// [dirty-industry] The Bulldoze tool's clean-up at `p`: a circle of the
/// tool's radius and `World::cleanup_quote`'s verdict (what the click does).
fn cleanup_site(w: &World, tools: &ToolState, p: SVec2) -> HoverSite {
    let r = tools.cleanup_radius.clamp(nd_sim::world::CLEANUP_MIN_RADIUS, nd_sim::world::CLEANUP_MAX_RADIUS);
    let n = 48;
    let outline: Vec<SVec2> = (0..n).map(|k| p + SVec2::from_angle(k as f32 / n as f32 * std::f32::consts::TAU) * r).collect();
    let verdict = w.cleanup_quote(p, r).map(|q| {
        format!(
            "Clean up {:.0} m round: {} stained cell{} ({:.1} cells of full contamination)
costs {} ({} per cell), a crew digs for {} days",
            q.radius,
            q.cells,
            if q.cells == 1 { "" } else { "s" },
            q.amount,
            thousands(q.cost),
            thousands(nd_sim::world::CLEANUP_COST),
            q.days
        )
    });
    HoverSite { outline, verdict, zone: false, warning: None, cleanup: true }
}

/// [dirty-industry] What a homes, shops or farm parcel at `p` would suffer
/// from the dirty plants around, as a warning for the hover label.
fn dirt_warning(w: &World, p: SVec2, lu: nd_sim::LandUse) -> Option<String> {
    use nd_sim::industry::{IndustryKind, Neighbour};
    if w.dirty.is_empty() {
        return None;
    }
    let who = match lu {
        nd_sim::LandUse::Industrial => Neighbour::Industry(IndustryKind::Farming),
        other => Neighbour::Land(other),
    };
    let e = w.dirt_exposure_at(p, who, None);
    if e < 0.1 {
        return None;
    }
    let worst = w.dirty.iter().filter(|s| nd_sim::industry::sensitivity(who, s.as_kind) > 0.0 && s.pos.distance(p) < s.reach).min_by(|a, b| a.pos.distance(p).total_cmp(&b.pos.distance(p)))?;
    let name = w.buildings.get(worst.building).map_or("dirty industry".to_string(), |b| b.name.clone());
    let d = worst.pos.distance(p);
    Some(match lu {
        nd_sim::LandUse::Industrial => format!("Next to {name} ({d:.0} m): no farm will open here (food output −{:.0}%)", 100.0 * nd_sim::world::ADJACENCY_OUTPUT_HIT * e),
        nd_sim::LandUse::Residential => format!("Next to {name} ({d:.0} m): homes here lose value (−{:.2}) and their people fall ill", nd_sim::world::ADJACENCY_VALUE_HIT * e),
        _ => format!("Next to {name} ({d:.0} m): land value −{:.2}, slow to build", nd_sim::world::ADJACENCY_VALUE_HIT * e),
    })
}

/// What the pointer at `p` is over for the active tool, and the sim's
/// verdict on it. None where the tool has no plot to show (roads, tolls,
/// rail pieces and docks have their own previews; erasing zones).
///
/// The Buildings tool's verdict is `tools::buildings::verdict_at` (any
/// lot, or unzoned ground a lot is made of, checked by `site_problem`; an
/// airport fitted to the ground), the same as the click. Each frame the
/// tool keeps its own in `ToolState::build_here`, which the mesh reads.
pub fn hover_site(w: &World, tools: &ToolState, p: SVec2) -> Option<HoverSite> {
    match tools.tool {
        Tool::Buildings => {
            let what = tools.build_item();
            // [dams] Drawing a dam wall: no plot under the pointer.
            if !on_a_plot(what) || tools.dam.is_some() {
                return None;
            }
            buildings_site(w, &crate::tools::buildings::verdict_at(w, what, p)?, p)
        }
        Tool::Bulldoze if tools.cleanup => Some(cleanup_site(w, tools, p)),
        Tool::Zone if tools.zone_mode != ZoneMode::Polygon => {
            let lu = tools.paint_use(tools.stroke.as_ref().map_or(tools.unzone, |s| s.erase))?;
            // [island-lots] No parcel under the pointer: say why at the
            // cursor (water, too far from a road, past the buildable land)
            // rather than show nothing, as a click there does nothing.
            let Some(i) = w.parcels.at(p) else {
                // [r30-ringlots] The gaps near the pointer are kept in the
                // tool state: the world is a new copy every batch.
                let why = w.no_parcel_why_cached(p, &tools.zone_gaps)?;
                return Some(HoverSite { outline: Vec::new(), verdict: Err(why.to_string()), zone: true, warning: None, cleanup: false });
            };
            let parcel = w.parcels.parcels.get(i)?;
            let verdict = match w.parcel_refusal(i, Some(lu)) {
                // [r4-hillside] Steep ground: how steep, and what is allowed.
                Some(why) => Err(match w.parcel_ground_note(i) {
                    Some(note) => format!("{why} ({note})"),
                    None => why.to_string(),
                }),
                None => Ok(format!("{} zoning", lu.label())),
            };
            let warning = if verdict.is_ok() { dirt_warning(w, nd_sim::geom::polygon_centroid(&parcel.polygon), lu) } else { None };
            Some(HoverSite { outline: parcel.polygon.clone(), verdict, zone: true, warning, cleanup: false })
        }
        _ => None,
    }
}

/// A whole number with thousands separators: 21,600.
pub fn thousands(x: f32) -> String {
    crate::ui::fmt::thousands(x as f64)
}

/// Whether the Buildings tool's item goes on a plot (tolls, rail pieces
/// and docks have previews of their own).
fn on_a_plot(what: nd_sim::Placeable) -> bool {
    use nd_sim::Placeable;
    !matches!(what, Placeable::Toll(_) | Placeable::Rail(_) | Placeable::Dock(_))
}

/// The Buildings tool's site from its verdict (`ToolState::build_here`):
/// a refusal with no site outlines the parcel under the point, if any, so
/// the red still shows where the pointer is.
fn buildings_site(w: &World, here: &crate::tools::BuildHere, p: SVec2) -> Option<HoverSite> {
    let outline = if here.outline.len() >= 3 { here.outline.clone() } else { w.parcels.parcels.get(w.parcels.at(p)?)?.polygon.clone() };
    let note = here.note();
    let verdict = if here.ok { Ok(format!("{}: {note}", here.title)) } else { Err(note) };
    Some(HoverSite { outline, verdict, zone: false, warning: None, cleanup: false })
}

/// The point standing in for the pointer: the remote API's pin, else the
/// pointer on the map.
pub fn hover_point(tools: &ToolState, cursor: &crate::camera::Cursor) -> Option<SVec2> {
    tools.cursor_pin.or(cursor.ground)
}

/// The site shown this frame, for the label.
#[derive(Resource, Default)]
pub struct PlotHover {
    pub site: Option<HoverSite>,
    pub at: Option<SVec2>,
}

const GREEN: [f32; 3] = [0.5, 6.0, 1.5];
const RED: [f32; 3] = [7.0, 0.45, 0.55];

/// The wall's height and the outline's width for a camera this far out,
/// in steps so a zoom rebuilds the mesh only now and then.
fn sizes(distance: f32, zone: bool) -> (f32, f32) {
    let h = ((distance * 0.02).clamp(6.0, 12.0) * 2.0).round() * 0.5;
    let lw = ((distance * 0.005).clamp(0.8, 3.5) * 4.0).round() * 0.25;
    if zone { (h * 0.6, lw * 0.8) } else { (h, lw) }
}

/// The highlight: a faint fill, a bright outline on the ground and a wall
/// rising from it, fading to nothing at `height` (additive, so the alpha
/// is the brightness).
fn highlight_mesh(w: &World, site: &HoverSite, height: f32, line_w: f32) -> MeshData {
    let mut m = MeshData::default();
    let poly = &site.outline;
    if poly.len() < 3 {
        return m;
    }
    let c = if site.verdict.is_ok() { GREEN } else { RED };
    let col = |a: f32| [c[0], c[1], c[2], a];
    let y = |p: SVec2| w.ground_height(p) + 0.3;
    let centre = poly.iter().copied().sum::<SVec2>() / poly.len() as f32;
    m.ground_polygon(poly, poly.iter().map(|&p| y(p)).fold(y(centre), f32::max) + 0.02, col(0.08));
    let n = poly.len();
    // Rows up the wall: (fraction of the height, alpha). Bright at the
    // foot, mostly gone a third of the way up, nothing at the top.
    const ROWS: [(f32, f32); 5] = [(0.0, 1.0), (0.1, 0.7), (0.35, 0.32), (0.7, 0.1), (1.0, 0.0)];
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        let d = (b - a).normalize_or_zero();
        if d == SVec2::ZERO {
            continue;
        }
        let side = SVec2::new(-d.y, d.x);
        let nrm = Vec3::new(side.x, 0.0, side.y);
        let (ya, yb) = (y(a), y(b));
        // The wall.
        let base = m.positions.len() as u32;
        for (t, alpha) in ROWS {
            push_vertex(&mut m, Vec3::new(a.x, ya + t * height, a.y), nrm, col(alpha));
            push_vertex(&mut m, Vec3::new(b.x, yb + t * height, b.y), nrm, col(alpha));
        }
        for r in 0..ROWS.len() as u32 - 1 {
            let (i0, i1, i2, i3) = (base + r * 2, base + r * 2 + 1, base + r * 2 + 3, base + r * 2 + 2);
            m.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
        }
        // The outline: a flat bright band, run on past each corner by half
        // its width so the corners close.
        let (a2, b2) = (a - d * line_w * 0.5, b + d * line_w * 0.5);
        let o = side * line_w * 0.5;
        let base = m.positions.len() as u32;
        let hot = [c[0] * 1.5 + 2.0, c[1] * 1.5 + 2.0, c[2] * 1.5 + 2.0, 1.0];
        for p in [a2 + o, b2 + o, b2 - o, a2 - o] {
            let h = if p.distance_squared(a2) < p.distance_squared(b2) { ya } else { yb };
            push_vertex(&mut m, Vec3::new(p.x, h + 0.08, p.y), Vec3::Y, hot);
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    m
}

/// [overlay] The highlight as a mesh overlay, kept in step with the
/// pointer and the verdict: rebuilt only when the site, its verdict or the
/// wall's size step changes; the pulse is the material's alpha.
pub struct PlotHoverMesh;

impl MeshOverlay for PlotHoverMesh {
    type Key = u64;
    type Param = (
        ResMut<'static, ToolState>,
        Res<'static, crate::camera::Cursor>,
        Query<'static, 'static, &'static crate::camera::OrbitCamera>,
        Res<'static, Time>,
        Res<'static, Lighting>,
        ResMut<'static, PlotHover>,
        Local<'static, Option<SVec2>>,
    );
    type Marker = PlotHoverTag;

    fn key((tools, cursor, cams, time, lighting, hover, last_ground): &mut SystemParamItem<Self::Param>, cx: &mut OverlayCx) -> Wanted<u64> {
        // The real pointer moving over the map takes over from a remote pin.
        if matches!(tools.tool, Tool::Buildings | Tool::Zone | Tool::Bulldoze | Tool::Edit | Tool::Inspect) && tools.cursor_pin.is_some() && cursor.ground.is_some() && last_ground.is_some() && cursor.ground != **last_ground {
            tools.cursor_pin = None;
        }
        **last_ground = cursor.ground;
        let w = &cx.sim.world;
        let at = hover_point(tools, cursor);
        // The Buildings tool's verdict was worked out this frame in
        // `tool_input` (`build_here`, from the same point): not again here.
        let site = at.and_then(|p| match (&tools.build_here, tools.tool) {
            (Some(here), Tool::Buildings) if on_a_plot(tools.build_item()) && tools.dam.is_none() => buildings_site(w, here, p),
            _ => hover_site(w, tools, p),
        });
        let distance = cams.iter().next().map_or(400.0, |c| c.distance);
        let key = site.as_ref().map(|s| {
            let (h, lw) = sizes(distance, s.zone);
            let mut hs = DefaultHasher::new();
            hash_f32s(&mut hs, s.outline.iter().copied());
            (format!("{:?}", s.verdict), s.zone, h.to_bits(), lw.to_bits(), w.relief).hash(&mut hs);
            hs.finish()
        });
        let mat = cx.mat(OverlayMat::PlotHover);
        if site.is_some() {
            // A soft pulse, a little quicker on a refusal.
            let speed = if site.as_ref().is_some_and(|s| s.verdict.is_err()) { 5.0 } else { 3.0 };
            if let Some(mut m) = cx.materials.get_mut(&mat) {
                // Dimmer at night, when the glow has nothing to compete with.
                let t = if lighting.follow_clock { w.clock.day_fraction() } else { (lighting.hour / 24.0).rem_euclid(1.0) };
                let daylight = smoothstep(-0.12, 0.30, ((t - 0.25) * std::f32::consts::TAU).sin());
                let k = 0.45 + 0.55 * daylight;
                m.base_color = Color::linear_rgba(k, k, k, 0.8 + 0.2 * (time.elapsed_secs() * speed).sin());
            }
        }
        hover.at = at;
        hover.site = site;
        match key {
            Some(k) => Wanted::Show(k),
            None => Wanted::Nothing,
        }
    }

    fn build((_, _, cams, _, _, hover, _): &mut SystemParamItem<Self::Param>, cx: &mut OverlayCx, _: &u64, out: &mut Pieces) {
        let Some(s) = &hover.site else { return };
        let distance = cams.iter().next().map_or(400.0, |c| c.distance);
        let (h, lw) = sizes(distance, s.zone);
        out.add(highlight_mesh(&cx.sim.world, s, h, lw), cx.mat(OverlayMat::PlotHover));
    }
}

/// [r24-cursor] The verdict for the cursor box: the Buildings tool's own
/// (`ToolState::build_here`, docks and rail pieces included), else the
/// Zone or clean-up site's. None when there is nothing to say (a zone
/// that can go, with no warning).
pub fn tool_info(tools: &ToolState, site: Option<&HoverSite>) -> Option<CursorInfo> {
    if tools.tool == Tool::Buildings {
        if tools.dam.is_some() {
            return None;
        }
        return tools.build_here.as_ref().map(|b| b.info());
    }
    // [r25-roadfix] (A2) Bulldoze over a road: the piece a click takes, or
    // "Whole road" (a warning) when it takes all of it.
    if tools.tool == Tool::Bulldoze && !tools.cleanup {
        let (whole, title, lines) = tools.bulldoze_note.as_ref()?;
        let lines: Vec<Line> = lines.iter().enumerate().map(|(i, l)| if i + 1 == lines.len() { if *whole { Line::warn(l.clone()) } else { Line::good(l.clone()) } } else { Line::plain(l.clone()) }).collect();
        return Some(CursorInfo::new("bulldoze", if *whole { Priority::Warning } else { Priority::Offer }, title.clone(), lines));
    }
    site_info(site?)
}

/// A Zone or clean-up site as a cursor box.
pub fn site_info(site: &HoverSite) -> Option<CursorInfo> {
    let (source, title) = match (site.zone, site.cleanup) {
        (true, _) => ("zone", "zoning"),
        (_, true) => ("cleanup", "clean-up"),
        _ => ("build", "building"),
    };
    Some(match &site.verdict {
        Ok(_) if site.warning.is_some() => CursorInfo::new(source, Priority::Warning, format!("Careful with this {title}"), vec![Line::warn(site.warning.clone().unwrap_or_default())]),
        Ok(_) if site.zone => return None,
        Ok(note) => {
            let mut lines: Vec<Line> = note.lines().map(Line::plain).collect();
            lines.push(Line::good(if site.cleanup { "click to clean up" } else { "click to build" }));
            let title = if site.cleanup { "Clean up here".to_string() } else { "Can go here".to_string() };
            CursorInfo::new(source, Priority::Offer, title, lines)
        }
        Err(why) => {
            let title = if site.cleanup { "Can't clean up here" } else if site.zone { "Can't zone here" } else { "Can't build here" };
            CursorInfo::new(source, Priority::Refusal, title, why.lines().map(Line::bad).collect())
        }
    })
}

/// The verdict for the box beside the pointer: what a click would do, or why not.
pub fn plot_hover_label(mut contexts: bevy_egui::EguiContexts, hover: Res<PlotHover>, tools: Res<ToolState>) -> Result {
    let Some(info) = tool_info(&tools, hover.site.as_ref()) else { return Ok(()) };
    let ctx = contexts.ctx_mut()?;
    submit(ctx, info);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_grow_with_distance_in_steps_and_stay_in_range() {
        let (near, _) = sizes(50.0, false);
        let (far, _) = sizes(5000.0, false);
        assert_eq!(near, 6.0);
        assert_eq!(far, 12.0);
        // Small zooms land on the same step: no rebuild.
        assert_eq!(sizes(400.0, false), sizes(410.0, false));
        assert!(sizes(500.0, true).0 < sizes(500.0, false).0);
    }

    #[test]
    fn the_wall_fades_to_nothing_and_takes_the_verdicts_colour() {
        let w = World::new(nd_sim::WorldConfig { emergencies: false, society: false, landscape: nd_sim::LandscapeParams::flat(), ..nd_sim::WorldConfig::default() });
        let sq = vec![SVec2::new(0.0, 0.0), SVec2::new(20.0, 0.0), SVec2::new(20.0, 20.0), SVec2::new(0.0, 20.0)];
        let ok = HoverSite { outline: sq.clone(), verdict: Ok("fits".into()), zone: false, warning: None, cleanup: false };
        let no = HoverSite { outline: sq, verdict: Err("no".into()), zone: false, warning: None, cleanup: false };
        let m = highlight_mesh(&w, &ok, 8.0, 1.0);
        let top = m.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
        assert!(top >= 8.0);
        // Every vertex at the top is fully faded.
        for (p, c) in m.positions.iter().zip(&m.colors) {
            if (p[1] - top).abs() < 1e-3 {
                assert_eq!(c[3], 0.0);
            }
        }
        assert!(m.colors.iter().all(|c| c[1] >= c[0]));
        let r = highlight_mesh(&w, &no, 8.0, 1.0);
        assert!(r.colors.iter().all(|c| c[0] >= c[1]));
    }

    /// [r24-cursor] Harvey's overlap: an airport the ground refuses showed
    /// the refusal under a second card saying "click to build". Now the
    /// tool's one verdict makes exactly one box, red, with no offer in it,
    /// and the Build panel's "Here:" line says the same.
    #[test]
    fn a_refused_airport_shows_one_red_box_and_no_offer() {
        let w = World::new(nd_sim::WorldConfig { emergencies: false, society: false, landscape: nd_sim::LandscapeParams::flat(), ..nd_sim::WorldConfig::default() });
        let size = nd_sim::airport::AirportSize::International;
        let p = SVec2::new(1500.0, 0.0);
        let why = w.plan_airport(size, p, None).expect_err("runs off the map");
        let mut t = ToolState::default();
        t.tool = Tool::Buildings;
        t.pick_build(nd_sim::Placeable::Airport(size));
        t.build_here = crate::tools::buildings::verdict_at(&w, t.build_item(), p);
        let here = t.build_here.clone().expect("a verdict");
        assert!(!here.ok);
        assert_eq!(here.note(), why, "the panel's Here: line is the sim's reason");
        let site = hover_site(&w, &t, p);
        let boxes: Vec<CursorInfo> = tool_info(&t, site.as_ref()).into_iter().collect();
        assert_eq!(boxes.len(), 1, "one box from the Buildings tool");
        let b = crate::ui::cursor_info::pick(&boxes).expect("drawn");
        assert_eq!(b.priority, Priority::Refusal);
        assert!(b.stripe().is_some());
        assert!(b.text().contains(&why), "{}", b.text());
        assert!(!b.text().contains("click to build"), "{}", b.text());
        // Even over ground with no parcel the refusal is said at the pointer.
        assert!(site.is_none() || site.as_ref().is_some_and(|s| s.verdict.is_err()));
    }

    /// A plain building on a plot by a road: one green box with its cost,
    /// the site's area and "click to build" once.
    #[test]
    fn a_normal_plot_shows_one_offer() {
        let mut w = World::new(nd_sim::WorldConfig { emergencies: false, society: false, landscape: nd_sim::LandscapeParams::flat(), ..nd_sim::WorldConfig::default() });
        w.add_road(&[SVec2::new(-300.0, 0.0), SVec2::new(300.0, 0.0)], 1, 1);
        w.economy.treasury = 1.0e7;
        let what = nd_sim::Placeable::Service(nd_sim::ServiceKind::Police, nd_sim::Tier::Mid);
        let mut t = ToolState::default();
        t.tool = Tool::Buildings;
        t.pick_build(what);
        let found = (0..40).flat_map(|i| [20.0f32, -20.0, 30.0, -30.0].map(|y| SVec2::new(-200.0 + i as f32 * 10.0, y))).find_map(|p| {
            let h = crate::tools::buildings::verdict_at(&w, t.build_item(), p)?;
            h.ok.then_some((p, h))
        });
        let (p, here) = found.expect("a police station fits somewhere along the street");
        t.build_here = Some(here.clone());
        let boxes: Vec<CursorInfo> = tool_info(&t, hover_site(&w, &t, p).as_ref()).into_iter().collect();
        assert_eq!(boxes.len(), 1);
        let b = &boxes[0];
        assert_eq!(b.priority, Priority::Offer);
        let text = b.text();
        assert_eq!(text.matches("click to build").count(), 1, "{text}");
        assert!(text.contains("costs") && text.contains("m²"), "{text}");
        assert!(here.outline.len() >= 3);
    }
}
