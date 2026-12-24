//! [sc-vehicles] Scale probe: the bounding box (length x, height y, width z)
//! of every vehicle body and movable thing the generators build, far and
//! near, and the wheel size, so each can be checked against its real size.
//! `cargo run -p nd_procgen --example scale_probe`

use nd_procgen::mesh::MeshData;
use nd_procgen::terrain::{boat_look_mesh, boat_mesh, car_ferry_mesh, freighter_hull_mesh, private_boat_mesh, private_boat_variants, ship_mesh, trawler_mesh, BoatLook};
use nd_procgen::vehicles::{body_length, vehicle_mesh, vehicle_mesh_near, NearDetail};
use nd_sim::vehicle::{BodyType, VehicleClass, VehicleModel};

fn bbox(ms: &[&MeshData]) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for m in ms {
        for p in &m.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    (lo, hi)
}

fn line(name: &str, ms: &[&MeshData]) {
    let (lo, hi) = bbox(ms);
    println!("{name:<34} L {:6.2}  H {:5.2}  W {:5.2}   (x {:6.2}..{:6.2}, y {:5.2}..{:5.2})", hi[0] - lo[0], hi[1] - lo[1].min(0.0), hi[2] - lo[2], lo[0], hi[0], lo[1], hi[1]);
}

fn main() {
    let pal = nd_procgen::palette::default_palette();
    println!("== road vehicles (far body; near body+wheels; wheel radius) ==");
    for body in BodyType::ALL {
        for class in [VehicleClass::Cheap, VehicleClass::Mid, VehicleClass::Expensive] {
            let m = VehicleModel { body, class, ..Default::default() };
            let far = vehicle_mesh(&m);
            line(&format!("{body:?}/{class:?} far (len {})", body_length(body)), &[&far.body]);
            if let Some(near) = vehicle_mesh_near(&m, pal, NearDetail::Near) {
                let bw = near.body_with_wheels();
                line(&format!("{body:?}/{class:?} near"), &[&bw]);
                let r: Vec<String> = near.wheels.iter().map(|w| format!("{:.2}@{:.2}", w.centre.y, w.centre.x)).collect();
                if let Some(w) = near.wheel_meshes.first() {
                    let (_, hi) = bbox(&[w]);
                    println!("{:<34} wheel r {:.3} (axle y/x: {})", "", hi[1], r.join(" "));
                }
            }
        }
    }
    for (boxed, n) in [(nd_sim::vehicle::CHASSIS_20, "semi 20ft"), (nd_sim::vehicle::CHASSIS_40, "semi 40ft")] {
        let m = VehicleModel { body: BodyType::Semi, boxed, ..Default::default() };
        line(&format!("{n} far (sim {})", nd_sim::vehicle::semi_length(boxed)), &[&vehicle_mesh(&m).body]);
        if let Some(near) = vehicle_mesh_near(&m, pal, NearDetail::Near) {
            line(&format!("{n} near"), &[&near.body_with_wheels()]);
        }
    }
    println!("== port and yard ==");
    line("straddle carrier", &[&nd_procgen::vehicles::straddle_carrier_mesh()]);
    line("spreader (40)", &[&nd_procgen::vehicles::spreader_mesh()]);
    for forty in [false, true] {
        let g = nd_procgen::container_geometry(forty, nd_procgen::BoxLook::Dry, 7, 0.0, pal);
        let parts: Vec<&MeshData> = g.parts.iter().collect();
        line(if forty { "container 40" } else { "container 20" }, &parts);
    }
    println!("== metro ==");
    let g = nd_procgen::metro::metro_car(0, pal);
    let parts: Vec<&MeshData> = g.parts.iter().collect();
    line(&format!("metro car (sim {})", nd_sim::subway::CAR_LEN), &parts);
    println!("== ships and boats ==");
    for k in [nd_sim::ports::ShipKind::Freighter, nd_sim::ports::ShipKind::Ferry, nd_sim::ports::ShipKind::CarFerry, nd_sim::ports::ShipKind::FishingBoat, nd_sim::ports::ShipKind::Yacht, nd_sim::ports::ShipKind::Sailboat] {
        line(&format!("boat_mesh {k:?} (size {:?})", nd_procgen::terrain::boat_size(k)), &[&boat_mesh(k, pal)]);
    }
    line("ship_mesh freighter", &[&ship_mesh(true, pal)]);
    line("ship_mesh ferry", &[&ship_mesh(false, pal)]);
    line("freighter hull", &[&freighter_hull_mesh(pal)]);
    line("car ferry", &[&car_ferry_mesh(pal)]);
    line("trawler", &[&trawler_mesh(false, pal)]);
    for look in [BoatLook::Sailboat, BoatLook::Speedboat, BoatLook::Yacht, BoatLook::Catamaran, BoatLook::Superyacht] {
        let (a, b) = boat_look_mesh(look, pal);
        line(&format!("berth look {look:?}"), &[&a, &b]);
    }
    for kind in [
        nd_sim::boats::BoatKind::Runabout,
        nd_sim::boats::BoatKind::Sailboat,
        nd_sim::boats::BoatKind::JetSki,
        nd_sim::boats::BoatKind::Yacht,
        nd_sim::boats::BoatKind::FishingBoat,
        nd_sim::boats::BoatKind::PoliceBoat,
        nd_sim::boats::BoatKind::Fireboat,
        nd_sim::boats::BoatKind::WaterAmbulance,
        nd_sim::boats::BoatKind::WorksBarge,
    ] {
        for v in 0..private_boat_variants(kind) {
            let (a, b, c) = private_boat_mesh(kind, v, pal);
            line(&format!("private {kind:?} v{v}"), &[&a, &b, &c]);
        }
    }
}
