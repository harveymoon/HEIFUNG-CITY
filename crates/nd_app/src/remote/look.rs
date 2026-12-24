//! How the city looks: the graphics settings and the map layers.

use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::*;
use crate::render::Overlays;
use nd_sim::survey::LandLayer;

/// [look] The graphics setting, the tier in force (the setting's or Auto's
/// pick, which takes effect next frame), the frame time and the effects.
pub(super) fn graphics_json(ctx: &Ctx) -> Value {
    let g = &ctx.stats.graphics;
    let tier = match ctx.lighting.quality {
        crate::render::QualitySetting::Fixed(q) => q,
        crate::render::QualitySetting::Auto => g.tier,
    };
    json!({
        "quality": ctx.lighting.quality.label().to_lowercase(), "tier": tier.label().to_lowercase(),
        "frame_ms": round(g.frame_ms), "sim_ms": round(g.sim_ms), "long_frames": g.long_frames.iter().map(|&(ms, sim_ms, tick)| json!({ "ms": round(ms), "sim_ms": round(sim_ms), "tick": tick })).collect::<Vec<_>>(), "auto_steps": g.steps, "reason": g.reason, "effects": g.effects,
        "weathering": ctx.lighting.weathering,
        "nature": ctx.lighting.nature.label(),
        "tone": ctx.lighting.tone.label(),
        "tilt_shift": ctx.lighting.tilt_shift,
        "power_icons": crate::ui::theme::power_icons_on(),
    })
}

/// Every map layer and whether it is on, the one showing (`active`, null
/// for none: they are exclusive) and the "show other projects" switch.
pub(super) fn overlays_json(o: &Overlays) -> Value {
    let mut m = serde_json::Map::new();
    for l in crate::map_layers::MAP_LAYERS {
        m.insert(l.key.into(), json!(o.get(l.key).unwrap_or(false)));
    }
    m.insert("land".into(), json!(o.land.map(|l| l.key())));
    m.insert("active".into(), json!(crate::map_layers::active(o).map(|l| l.key())));
    m.insert("projects".into(), json!(o.projects));
    Value::Object(m)
}

/// `overlay`: the map layers. They are exclusive (`crate::map_layers`):
/// turning one on turns every other off; turning the one showing off
/// leaves none.
pub(super) fn overlay(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    use crate::map_layers::{self as ml, LayerId};
    let o = &mut ctx.overlays;
    let unknown = |k: &str| format!("unknown layer {k:?}; one of none, {}", ml::keys().join(", "));
    let parse = |k: &str| -> Result<Option<LayerId>, String> {
        if k.is_empty() || k.eq_ignore_ascii_case("none") || k.eq_ignore_ascii_case("off") {
            Ok(None)
        } else {
            LayerId::parse(k).map(Some).ok_or_else(|| unknown(k))
        }
    };
    let switch = |o: &mut Overlays, l: LayerId, on: bool| {
        if on {
            ml::set_active(o, Some(l));
        } else if ml::active(o) == Some(l) {
            ml::set_active(o, None);
        }
    };
    // `{active: "traffic" | "none"}`: the layer to show.
    match cmd.get("active") {
        None => {}
        Some(Value::Null) => ml::set_active(o, None),
        Some(_) => {
            let k = opt_str(cmd, "active")?.unwrap_or("none");
            ml::set_active(o, parse(k)?);
        }
    }
    // [r23-views] `{junction: "a" | "b" | "none"}`: the Route view on the
    // selected street's junction at its first or other end, or the street.
    if let Some(j) = opt_str(cmd, "junction")? {
        let end = match j.to_ascii_lowercase().as_str() {
            "a" | "1" => 1,
            "b" | "2" => 2,
            "none" | "street" | "0" | "" => 0,
            other => return Err(format!("junction {other:?}: a, b or none")),
        };
        ml::ROUTE_END.store(end, std::sync::atomic::Ordering::Relaxed);
    }
    // `{layer, on}` (on omitted toggles).
    if let Some(layer) = opt_str(cmd, "layer")? {
        let on = opt_bool(cmd, "on")?;
        if layer == "projects" {
            o.projects = on.unwrap_or(!o.projects);
        } else {
            match parse(layer)? {
                Some(l) => {
                    let now = ml::active(o) == Some(l);
                    switch(o, l, on.unwrap_or(!now));
                }
                None => ml::set_active(o, None),
            }
        }
    }
    // `{land: "oil"}` shows a land layer, `"none"` (or null) hides
    // whichever land layer shows.
    match cmd.get("land") {
        None => {}
        Some(Value::Null) => {
            if o.land.is_some() {
                o.land = None;
            }
        }
        Some(_) => {
            let k = opt_str(cmd, "land")?.unwrap_or("none");
            match parse(k)? {
                Some(l @ LayerId::Land(_)) => ml::set_active(o, Some(l)),
                Some(_) => return Err(format!("{k:?} is not a land layer; one of none, {}", LandLayer::ALL.iter().map(|l| l.key()).collect::<Vec<_>>().join(", "))),
                None => o.land = None,
            }
        }
    }
    // The older form, a bool per layer name: true shows it (alone).
    for l in ml::MAP_LAYERS {
        if let Some(b) = opt_bool(cmd, l.key)? {
            switch(o, LayerId::parse(l.key).expect("registry key"), b);
        }
    }
    if let Some(b) = opt_bool(cmd, "projects")? {
        o.projects = b;
    }
    Ok(overlays_json(o))
}

/// `lighting {hour?, follow_clock?, weather?}`: the time of day the view
/// shows, and [show-weather] whether the weather is drawn.
pub(super) fn lighting(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let l = &mut ctx.lighting;
    if let Some(h) = opt_f32(cmd, "hour")? {
        l.hour = h.clamp(0.0, 24.0);
        // Asking for an hour means wanting to see it.
        l.follow_clock = false;
    }
    if let Some(b) = opt_bool(cmd, "follow_clock")? {
        l.follow_clock = b;
    }
    if let Some(b) = opt_bool(cmd, "weather")? {
        l.show_weather = b;
    }
    let hour = l.shown_hour(&ctx.sim.world.clock);
    let l = &ctx.lighting;
    Ok(json!({ "follow_clock": l.follow_clock, "hour": hour, "pinned_hour": l.hour, "heat_vision": l.heat, "weather": l.show_weather }))
}

pub(super) fn heat_vision(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let l = &mut ctx.lighting;
    l.heat = opt_bool(cmd, "on")?.unwrap_or(!l.heat);
    Ok(json!({ "heat_vision": l.heat }))
}

/// [photo] `photo_mode {on?}`: hide all of egui (F10 in game); applied
/// from this frame's pass on, so a following `screenshot` is clean.
/// `size: [w, h]` also sets the window's inner size in physical pixels,
/// so shots come out at a known size whatever the desktop did to the window.
pub(super) fn photo_mode(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let size = match cmd.get("size") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let wh = v.as_array().filter(|a| a.len() == 2).and_then(|a| Some((a[0].as_u64()?, a[1].as_u64()?)));
            match wh {
                Some((w, h)) if (320..=7680).contains(&w) && (240..=4320).contains(&h) => Some((w as u32, h as u32)),
                _ => return Err("size must be [w, h] in pixels, 320..7680 by 240..4320".into()),
            }
        }
    };
    // `on` alone toggles only when nothing else was asked for.
    let on = opt_bool(cmd, "on")?;
    let f = &mut ctx.flags;
    f.photo_mode = on.unwrap_or(if size.is_some() { f.photo_mode } else { !f.photo_mode });
    let mut window_size = None;
    if let Ok(mut win) = ctx.window.single_mut() {
        if let Some((w, h)) = size {
            win.resolution.set_physical_resolution(w, h);
        }
        window_size = Some([win.resolution.physical_width(), win.resolution.physical_height()]);
    }
    Ok(json!({ "photo_mode": f.photo_mode, "window": window_size }))
}

/// [r45-cars] `vehicle_show {at, models?, heading?, spacing?, people?, off?}`:
/// vehicle models set down on the map for a picture, side by side.
pub(super) fn vehicle_show(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    use crate::render::show_cars::ShownCar;
    use nd_sim::{BodyType, VehicleModel};
    let mut cars = Vec::new();
    if !opt_bool(cmd, "off")?.unwrap_or(false) {
        let at = opt_vec2(cmd, "at")?.ok_or("at: [x, y] is needed (or off: true)")?;
        let models: Vec<VehicleModel> = match cmd.get("models") {
            None | Some(Value::Null) => BodyType::ALL.iter().map(|&body| VehicleModel { body, ..Default::default() }).collect(),
            Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("models: {e}"))?,
        };
        let heading = opt_f32(cmd, "heading")?.unwrap_or(0.0);
        let spacing = opt_f32(cmd, "spacing")?.unwrap_or(3.2).clamp(1.0, 60.0);
        let people = opt_u64(cmd, "people")?.unwrap_or(0).min(80) as u8;
        let right = nd_sim::Vec2::new(-heading.sin(), heading.cos());
        cars.extend(models.into_iter().take(80).enumerate().map(|(i, model)| ShownCar { model, at: at + right * (spacing * i as f32), heading, people }));
    }
    let n = cars.len();
    ctx.vehicle_show.cars = cars;
    ctx.vehicle_show.version += 1;
    Ok(json!({ "shown": n }))
}

/// [look] `graphics {quality: auto|low|medium|high}` pins the tier (for
/// screenshots that must compare) or hands it back to Auto.
pub(super) fn graphics(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    if let Some(q) = opt_str(cmd, "quality")?.or(opt_str(cmd, "tier")?) {
        ctx.lighting.quality = crate::render::QualitySetting::parse(q).ok_or_else(|| format!("unknown quality {q:?}; auto, low, medium or high"))?;
    }
    // [r12-grime] Grime and soft edges on or off for this run (the
    // Settings checkbox saves; this does not).
    if let Some(on) = opt_bool(cmd, "weathering")? {
        ctx.lighting.weathering = on;
    }
    // [r19-wild] Nature detail for this run (the Settings window saves).
    if let Some(n) = opt_str(cmd, "nature")? {
        ctx.lighting.nature = crate::render::NatureDetail::parse(n).ok_or_else(|| format!("unknown nature detail {n:?}; off, low or full"))?;
    }
    // [r36-light] The tone curve and photo mode's tilt-shift, for this run.
    if let Some(t) = opt_str(cmd, "tone")? {
        ctx.lighting.tone = crate::render::ToneCurve::parse(t).ok_or_else(|| format!("unknown tone {t:?}; agx, tony, aces or filmic"))?;
    }
    if let Some(on) = opt_bool(cmd, "tilt_shift")? {
        ctx.lighting.tilt_shift = on;
    }
    // [r18-power] The outage icons, for this run.
    if let Some(on) = opt_bool(cmd, "power_icons")? {
        crate::ui::theme::set_power_icons(on, false);
    }
    Ok(graphics_json(ctx))
}
