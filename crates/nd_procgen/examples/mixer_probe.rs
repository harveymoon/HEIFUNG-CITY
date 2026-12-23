//! [r22-signs] Writes a concrete mixer's far and near meshes as OBJ files
//! (with vertex colours) for a look, and prints their triangle counts.
//! `cargo run -p nd_procgen --example mixer_probe -- <out dir>`

use nd_procgen::vehicles::{vehicle_mesh, vehicle_mesh_near, NearDetail};
use nd_sim::vehicle::{BodyType, Livery, VehicleModel};
use std::fmt::Write;

fn obj(m: &nd_procgen::mesh::MeshData) -> String {
    let mut s = String::new();
    for (p, c) in m.positions.iter().zip(&m.colors) {
        let _ = writeln!(s, "v {} {} {} {} {} {}", p[0], p[1], p[2], c[0], c[1], c[2]);
    }
    for t in m.indices.chunks_exact(3) {
        let _ = writeln!(s, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1);
    }
    s
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let pal = nd_procgen::palette::default_palette();
    for (name, livery) in [("plain", Livery::None), ("fleet", Livery::Fleet(3, 4))] {
        let m = VehicleModel { body: BodyType::Mixer, livery, ..Default::default() };
        let far = vehicle_mesh(&m);
        println!("{name} far: {} triangles", far.triangles());
        std::fs::write(format!("{out}/mixer_{name}_far.obj"), obj(&far.body)).unwrap();
        let near = vehicle_mesh_near(&m, pal, NearDetail::Near).unwrap();
        println!("{name} near: {} triangles", near.triangles());
        std::fs::write(format!("{out}/mixer_{name}_near.obj"), obj(&near.body_with_wheels())).unwrap();
    }
}
