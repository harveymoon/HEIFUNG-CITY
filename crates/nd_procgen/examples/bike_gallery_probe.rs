//! [r31-vehicles] Every motorcycle and scooter kind's far and near model
//! (step 3) as JSON, for the gallery picture (`tools`-free: a Python script
//! draws them). Writes one file per kind and model to the folder given.
//!
//! cargo run --profile fast -p nd_procgen --features probes --example bike_gallery_probe -- <out dir>

use nd_procgen::vehicles::{bike_model, vehicle_mesh, vehicle_mesh_near, BikeKind, NearDetail};
use nd_procgen::{MeshData, Palette};

fn dump(m: &MeshData) -> String {
    let p: Vec<String> = m.positions.iter().map(|v| format!("[{:.4},{:.4},{:.4}]", v[0], v[1], v[2])).collect();
    let c: Vec<String> = m.colors.iter().map(|v| format!("[{:.3},{:.3},{:.3}]", v[0], v[1], v[2])).collect();
    let i: Vec<String> = m.indices.iter().map(|v| v.to_string()).collect();
    format!("{{\"p\":[{}],\"c\":[{}],\"i\":[{}]}}", p.join(","), c.join(","), i.join(","))
}

fn main() {
    let out = std::env::args().nth(1).expect("an output folder");
    std::fs::create_dir_all(&out).expect("folder");
    let pal = Palette::default();
    for kind in BikeKind::ALL {
        let m = bike_model(kind);
        for (tag, v) in [("far", vehicle_mesh(&m)), ("near", vehicle_mesh_near(&m, &pal, NearDetail::Near).expect("near"))] {
            let body = v.body_with_wheels();
            let tris = v.triangles();
            let json = format!("{{\"kind\":\"{}\",\"model\":\"{tag}\",\"tris\":{tris},\"body\":{},\"lights\":{},\"fx\":{}}}", kind.label(), dump(&body), dump(&v.lights), dump(&v.fx));
            let path = format!("{out}/{}_{tag}.json", kind.label().replace(' ', "_"));
            std::fs::write(&path, json).expect("write");
            println!("{path}: {tris} triangles");
        }
    }
}
