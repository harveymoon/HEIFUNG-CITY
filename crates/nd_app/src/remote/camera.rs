//! `camera`: pose, mode and follow; the pose as `status` reports it.

use bevy::prelude::*;
use serde_json::{json, Value};

use super::ctx::Ctx;
use super::view::*;
use crate::camera::CameraMode;
use crate::tools::Selection;

pub(super) fn camera_pose(ctx: &Ctx) -> Value {
    match *ctx.mode {
        CameraMode::Walk => {
            let w = &ctx.walk;
            json!({ "mode": "walk", "pos": [round(w.pos.x), round(w.pos.y), round(w.pos.z)], "yaw": round(w.yaw), "pitch": round(w.pitch) })
        }
        CameraMode::Drive => match ctx.drive.car {
            Some(c) => json!({ "mode": "drive", "pos": [round(c.pos.x), round(c.floor), round(c.pos.y)], "heading": round(c.heading), "speed": round(c.v) }),
            None => json!({ "mode": "drive" }),
        },
        CameraMode::Orbit => match ctx.cams.iter().next() {
            Some(cam) => {
                // The eye as `control_camera` will place it from these
                // parameters; the transform itself lags a frame behind a
                // remote camera command.
                // [r25-camwalk] (P25-1) Kept over the ground as drawn.
                let eye = crate::camera::lifted_eye(&ctx.sim.world, ctx.tools.depth, cam);
                json!({
                    "mode": "orbit", "target": [round(cam.target.x), round(cam.target.z)], "distance": round(cam.distance),
                    "yaw": round(cam.yaw), "pitch": round(cam.pitch), "eye": [round(eye.x), round(eye.y), round(eye.z)],
                })
            }
            None => json!({ "mode": "orbit" }),
        },
    }
}

pub(super) fn camera(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    // Any explicit pose ends a follow and a flight; `follow` below may
    // start a new one.
    // [r23-views] A bad bookmark slot is refused before anything changes.
    for k in ["bookmark_save", "bookmark"] {
        if let Some(n) = opt_u64(cmd, k)? {
            if n == 0 || n as usize > crate::camera_bookmarks::SLOTS {
                return Err(format!("{k} {n}: 1..{}", crate::camera_bookmarks::SLOTS));
            }
        }
    }
    ctx.follow.stop();
    ctx.fly.flight = None;
    // [r23-views] Camera bookmarks (`camera_bookmarks`): keep the view in
    // a slot 1..4, or fly to one.
    let slot = |n: u64| (n as usize).checked_sub(1).filter(|s| *s < crate::camera_bookmarks::SLOTS).ok_or_else(|| format!("bookmark slot {n}: 1..{}", crate::camera_bookmarks::SLOTS));
    if let Some(n) = opt_u64(cmd, "bookmark_save")? {
        let s = slot(n)?;
        let cam = ctx.cams.iter().next().ok_or("no orbit camera")?;
        let v = crate::camera_bookmarks::save(&ctx.sim, s, cam)?;
        return Ok(json!({ "bookmark_saved": n, "view": v, "camera": camera_pose(ctx) }));
    }
    if let Some(n) = opt_u64(cmd, "bookmark")? {
        let s = slot(n)?;
        *ctx.mode = CameraMode::Orbit;
        let Some(v) = crate::camera_bookmarks::get(&ctx.sim, s) else { return Err(format!("no view kept in bookmark {n}")) };
        crate::camera_bookmarks::recall(&ctx.sim, s, &mut ctx.fly);
        return Ok(json!({ "bookmark": n, "flying_to": v }));
    }
    let was = *ctx.mode;
    if let Some(mode) = opt_str(cmd, "mode")? {
        *ctx.mode = match mode.to_ascii_lowercase().as_str() {
            "orbit" => CameraMode::Orbit,
            "walk" => CameraMode::Walk,
            "drive" => CameraMode::Drive,
            _ => return Err(format!("unknown camera mode {mode:?}; orbit, walk or drive")),
        };
    } else if was == CameraMode::Walk && field(cmd, "distance").is_some() {
        // [r25-camwalk] (P25-2) A distance is an orbit's: it leaves walk
        // mode for the orbit view (the photographer's "orbit" pictures
        // came out at street level).
        *ctx.mode = CameraMode::Orbit;
    }
    // [r25-camwalk] Out of the street view into the orbit with a pose
    // given: the orbit keeps that pose (not the one over where the walk
    // or the drive ended).
    let posed = ["look_at", "x", "z", "y", "distance", "yaw", "pitch"].iter().any(|k| field(cmd, k).is_some());
    if was.street() && *ctx.mode == CameraMode::Orbit && posed {
        ctx.walk.keep_orbit = true;
    }
    let w = &ctx.sim.world;
    let mut follow: Option<Selection> = None;
    if let Some(f) = field(cmd, "follow") {
        // A citizen id, a car id, or an object {citizen|car|building: id}.
        let (kind, id) = match f {
            Value::Object(m) => m.iter().next().map(|(k, v)| (k.as_str(), v)).ok_or("follow: empty object")?,
            v => ("citizen", v),
        };
        follow = Some(match kind {
            "citizen" => {
                // A bare id may name a citizen or a car; try both.
                let cid: nd_sim::CitizenId = key_from(id)?;
                let car: nd_sim::CarId = key_from(id)?;
                if w.citizens.contains_key(cid) {
                    Selection::Citizen(cid)
                } else if w.traffic.cars.contains_key(car) {
                    Selection::Car(car)
                } else {
                    return Err("follow: no such citizen or car".into());
                }
            }
            "car" => {
                let id = key_from(id)?;
                if !w.traffic.cars.contains_key(id) {
                    return Err("follow: no such car".into());
                }
                Selection::Car(id)
            }
            "building" => {
                let id = key_from(id)?;
                if !w.buildings.contains_key(id) {
                    return Err("follow: no such building".into());
                }
                Selection::Building(id)
            }
            "bot" => {
                let id = key_from(id)?;
                if !w.bots.bots.contains_key(id) {
                    return Err("follow: no such delivery bot".into());
                }
                Selection::Bot(id)
            }
            // [fire-scene]
            "unit" => {
                let id = key_from(id)?;
                if crate::fire_scene::unit_pose(w, id, ctx.sim.frac()).is_none() {
                    return Err("follow: no such unit out of its station".into());
                }
                Selection::Unit(id)
            }
            // [train-inspect]
            "train" => {
                let id = key_from(id)?;
                if !w.rail.trains.contains_key(id) {
                    return Err("follow: no such train".into());
                }
                Selection::Train(id)
            }
            "metro" => {
                let id = key_from(id)?;
                if !w.subway.trains.contains_key(id) {
                    return Err("follow: no such metro train".into());
                }
                Selection::Metro(id)
            }
            // [ferry-routes]
            "ship" => {
                let id = key_from(id)?;
                if !w.ports.ships.contains_key(id) {
                    return Err("follow: no such ship".into());
                }
                Selection::Ship(id)
            }
            // [r18-water]
            "boat" => {
                let id = key_from(id)?;
                if !w.boats.boats.contains_key(id) {
                    return Err("follow: no such boat".into());
                }
                Selection::Boat(id)
            }
            _ => return Err("follow: one of citizen, car, bot, building, train, metro, ship, boat".into()),
        });
    }
    let look_at = opt_vec2(cmd, "look_at")?;
    let x = opt_f32(cmd, "x")?;
    let z = opt_f32(cmd, "z")?.or(opt_f32(cmd, "y")?);
    let distance = opt_f32(cmd, "distance")?;
    let yaw = opt_f32(cmd, "yaw")?;
    let pitch = opt_f32(cmd, "pitch")?;
    // [pt-ux] Underground the orbit may go below the ground.
    let min_pitch = crate::camera::min_pitch(ctx.tools.depth);
    let mut applied = false;
    for mut cam in &mut ctx.cams {
        if let Some(p) = look_at {
            cam.target = Vec3::new(p.x, 0.0, p.y);
        }
        if let Some(x) = x {
            cam.target.x = x;
        }
        if let Some(z) = z {
            cam.target.z = z;
        }
        if let Some(d) = distance {
            // [r31-island] Up to the map's own cap (`camera::orbit_max`).
            cam.distance = d.clamp(crate::camera::ORBIT_MIN, crate::camera::orbit_max(&ctx.sim.world));
        }
        if let Some(y) = yaw {
            cam.yaw = y;
        }
        if let Some(p) = pitch {
            cam.pitch = p.clamp(min_pitch, 1.5);
        }
        if let Some(sel) = follow {
            // Start on the thing right away rather than one frame later.
            let p = crate::camera::thing_pose(&ctx.sim, sel).map(|t| t.pos);
            if let Some(p) = p {
                cam.target = Vec3::new(p.x, 0.0, p.y);
                if distance.is_none() {
                    cam.distance = cam.distance.min(90.0);
                }
            }
        }
        applied = true;
    }
    if !applied {
        return Err("no camera yet".into());
    }
    // Walk mode: `look_at`/x/z place the eye; yaw/pitch turn the head.
    if *ctx.mode == CameraMode::Walk {
        let walk = &mut ctx.walk;
        if let Some(p) = look_at {
            walk.pos.x = p.x;
            walk.pos.z = p.y;
        }
        if let Some(x) = x {
            walk.pos.x = x;
        }
        if let Some(z) = z {
            walk.pos.z = z;
        }
        // [r14-photofix] Never inside a parked car. [r17-fixes] On a
        // footway, not in a tree or on the lake (photo F8). [r25-camwalk]
        // (P25-2) On open pavement, clear of walls and columns.
        if look_at.is_some() || x.is_some() || z.is_some() {
            let (p, _) = crate::camera::walk_start(&ctx.sim.world, Vec2::new(walk.pos.x, walk.pos.z));
            walk.pos = Vec3::new(p.x, crate::camera::walk_eye_at(&ctx.sim.world, p), p.y);
        }
        if let Some(y) = yaw {
            walk.yaw = y;
        }
        if let Some(p) = pitch {
            walk.pitch = p.clamp(-1.35, 1.35);
        }
    }
    if let Some(sel) = follow {
        let generation = ctx.sim.generation;
        ctx.follow.start(sel, generation);
    }
    Ok(json!({ "camera": camera_pose(ctx), "following": follow.map(|s| selection(&ctx.sim.world, s)) }))
}
