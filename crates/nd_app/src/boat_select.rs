//! [r18-water] The residents' private boats (`world.boats`) as things to
//! select, like cars: the click on one (at its berth or out on the water),
//! the outline, its title, what it is doing, its speed and heading.

use bevy::prelude::*;
use nd_sim::boats::{BoatId, DutyPhase, Leg, Mooring, KNOT};
use nd_sim::{Vec2 as SVec2, World};

use crate::overlay::shapes::{vehicle_box, GOLD};

/// The boat under `p` (its hull and a little round it), nearest first.
pub fn pick(w: &World, p: SVec2, f: f32) -> Option<BoatId> {
    w.boats
        .boats
        .iter()
        .filter_map(|(id, b)| {
            let (c, d) = b.pose(f);
            let (len, beam) = b.kind.size();
            let rel = p - c;
            let (along, across) = (rel.dot(d).abs(), rel.perp_dot(d).abs());
            (along <= len * 0.5 + 1.5 && across <= beam * 0.5 + 1.5).then_some((rel.length(), id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

/// Where it is and its heading (radians), at the fraction `f` of the tick.
pub fn pose(w: &World, id: BoatId, f: f32) -> Option<(SVec2, f32)> {
    w.boats.boats.get(id).map(|b| {
        let (p, d) = b.pose(f);
        (p, d.y.atan2(d.x))
    })
}

/// The owning household's name for it: its eldest member's.
pub fn owner_name(w: &World, id: BoatId) -> Option<String> {
    let b = w.boats.boats.get(id)?;
    let hh = w.households.get(b.owner)?;
    hh.members.iter().filter_map(|m| w.citizens.get(*m)).max_by_key(|c| c.age).map(|c| c.name.clone())
}

/// "Sea Breeze  ·  runabout"; [r18-eboats] "Fireboat 1  ·  Harbour Fire
/// Station".
pub fn title(w: &World, id: BoatId) -> String {
    let Some(b) = w.boats.boats.get(id) else { return "a boat".into() };
    if b.mooring == Mooring::Station {
        return format!("{}  ·  {}", b.name, w.buildings.get(b.dock).map_or_else(|| b.kind.label().to_string(), |x| x.name.clone()));
    }
    // [r22-islands] A works barge: for which site.
    if let Some(r) = b.barge.as_ref() {
        return format!("{}  ·  works barge for {}", b.name, w.buildings.get(r.site).map_or("a site".to_string(), |x| x.name.clone()));
    }
    format!("{}  ·  {}", b.name, b.kind.label())
}

/// [r18-eboats] An emergency boat's call: what and where, as the
/// Emergencies window names it.
pub fn duty_call(w: &World, id: BoatId) -> Option<String> {
    let d = w.boats.boats.get(id)?.duty.as_ref()?;
    let i = w.services.incident(d.incident)?;
    Some(format!("{} at {}", i.title(), i.place))
}

/// [r18-eboats] "ETA 09:41 (in 6 min)", or "on scene since 09:41".
pub fn duty_eta(w: &World, id: BoatId) -> Option<String> {
    let d = w.boats.boats.get(id)?.duty.as_ref()?;
    let now = w.clock.tick;
    let hhmm = |t: u64| {
        let m = t % nd_sim::clock::MINUTES_PER_DAY;
        format!("{:02}:{:02}", m / 60, m % 60)
    };
    Some(match d.phase {
        DutyPhase::Sailing | DutyPhase::Ashore if d.eta > now => format!("ETA {} (in {} min)", hhmm(d.eta), d.eta - now),
        DutyPhase::Sailing | DutyPhase::Ashore => format!("ETA {} (running {} min late)", hhmm(d.eta), now - d.eta),
        DutyPhase::OnScene | DutyPhase::Fighting => match w.services.incident(d.incident).and_then(|i| i.arrived) {
            Some(a) => format!("on scene since {}, {} min after the call", hhmm(a), a.saturating_sub(w.services.incident(d.incident).and_then(|i| i.reported).unwrap_or(a))),
            None => "on scene".into(),
        },
        DutyPhase::Rejoining => format!("crew back aboard by {}", hhmm(d.until)),
        DutyPhase::Returning => "heading back to its berth".into(),
    })
}

/// Where it is kept, in words.
pub fn home_berth(w: &World, id: BoatId) -> String {
    let Some(b) = w.boats.boats.get(id) else { return String::new() };
    let place = w.buildings.get(b.dock).map_or("a dock".to_string(), |x| x.name.clone());
    match b.mooring {
        Mooring::Marina => format!("berth {} at {place}", b.slot + 1),
        Mooring::Home => format!("its owner's own dock at {place}"),
        Mooring::Station => match b.port.and_then(|p| w.buildings.get(p)) {
            Some(d) => format!("{place}'s berth at {}", d.name),
            None => format!("{place}'s own jetty"),
        },
        Mooring::Works => match b.barge.as_ref() {
            Some(r) => format!("hired for the run from {}", r.from_name),
            None => "hired for a run".into(),
        },
    }
}

/// What it is doing, in a few words.
pub fn doing(w: &World, id: BoatId) -> String {
    let Some(b) = w.boats.boats.get(id) else { return String::new() };
    // [r18-eboats] An emergency boat: on a call, or ready.
    if b.mooring == Mooring::Station {
        let Some(d) = &b.duty else {
            return match &b.trip {
                Some(_) => "heading back to its berth".into(),
                None if w.crewed_units(b.dock) > 0 => "at its berth, crewed and ready".into(),
                None => "at its berth, no crew on duty".into(),
            };
        };
        let call = duty_call(w, id).unwrap_or_else(|| "a call".into());
        return match d.phase {
            DutyPhase::Sailing if d.support => format!("lights on, to help at {call}"),
            DutyPhase::Sailing => format!("lights on, to {call}: landing at {}", d.landing.name),
            DutyPhase::Ashore => format!("tied up at {}, the crew on their way to {call}", d.landing.name),
            DutyPhase::OnScene if b.kind == nd_sim::boats::BoatKind::Fireboat => format!("its crew ashore fighting {call} with a portable pump"),
            DutyPhase::OnScene => format!("its crew at {call}"),
            DutyPhase::Fighting => format!("monitors on {call}, from the water"),
            DutyPhase::Rejoining if d.patient.is_some() => "the crew carrying the patient down to the boat".into(),
            DutyPhase::Rejoining => format!("the crew walking back to the boat at {}", d.landing.name),
            DutyPhase::Returning if d.patient.is_some() => "patient aboard, heading for the hospital".into(),
            DutyPhase::Returning => "done, heading back to its berth".into(),
        };
    }
    // [r22-islands] A works barge: the site card's words.
    if let Some(r) = b.barge.as_ref() {
        return w.site_barge_note(r.site).unwrap_or_else(|| format!("a works barge, {}", r.phase.key()));
    }
    match &b.trip {
        None => {
            if b.last_home / 1440 == w.clock.day() && b.last_home > 0 {
                "tied up at its berth, back from a trip today".into()
            } else {
                "tied up at its berth".into()
            }
        }
        Some(t) => match t.leg {
            Leg::Out => format!("heading out for {}: {}", t.purpose.label(), t.to),
            Leg::Stay => match t.purpose {
                nd_sim::boats::Purpose::Lunch => format!("tied up for lunch at {}", t.to),
                nd_sim::boats::Purpose::Swim => format!("at anchor {}, a swim", t.to),
                nd_sim::boats::Purpose::Fishing => "drifting over the fishing grounds, lines out".into(),
                nd_sim::boats::Purpose::Visit => format!("visiting {}", t.to),
                _ => format!("idling on {}", t.to),
            },
            Leg::Back => "heading home".into(),
        },
    }
}

/// Speed now in knots, and the compass heading (degrees, and N/NE/...).
pub fn speed_heading(w: &World, id: BoatId, f: f32) -> (f32, f32, &'static str) {
    let Some(b) = w.boats.boats.get(id) else { return (0.0, 0.0, "") };
    let mps = b.speed_per_tick() / w.config.traffic_seconds_per_tick.max(1e-3);
    let (_, d) = b.pose(f);
    let deg = crate::drive::bearing(d.y.atan2(d.x));
    (mps / KNOT, deg, crate::drive::compass_point(deg))
}

pub fn draw(gizmos: &mut Gizmos, w: &World, id: BoatId, f: f32) {
    let Some(b) = w.boats.boats.get(id) else { return };
    let (p, d) = b.pose(f);
    let (len, beam) = b.kind.size();
    vehicle_box(gizmos, p, d.y.atan2(d.x), len + 1.2, beam + 1.0, nd_sim::landscape::WATER_LEVEL + 0.8, GOLD);
    // Where it is going: a dim line along the rest of its way out, a post
    // at the far end.
    if let Some(t) = &b.trip {
        if t.leg == Leg::Out {
            let len_path = t.length();
            let mut pts = vec![p];
            let mut acc = 0.0;
            for wq in t.path.windows(2) {
                let seg = wq[0].distance(wq[1]);
                if acc + seg > t.s {
                    pts.push(wq[1]);
                }
                acc += seg;
            }
            let y = nd_sim::landscape::WATER_LEVEL + 0.6;
            let col = Color::linear_rgba(1.0, 0.8, 0.3, 0.5);
            gizmos.linestrip(pts.iter().map(|q| Vec3::new(q.x, y, q.y)), col);
            if let Some(end) = t.path.last().filter(|_| len_path > 1.0) {
                gizmos.line(Vec3::new(end.x, y, end.y), Vec3::new(end.x, y + 14.0, end.y), col);
            }
        }
    }
}
