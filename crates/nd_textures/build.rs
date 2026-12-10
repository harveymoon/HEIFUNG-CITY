//! [r36-tex] Fail the build when the texture sets are Git LFS pointer files
//! (a checkout without git-lfs, or with GIT_LFS_SKIP_SMUDGE): embedding them
//! would build an exe that cannot read its textures.

use std::io::Read;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/textures");
    println!("cargo:rerun-if-changed={}", root.display());
    let Ok(sets) = std::fs::read_dir(&root) else {
        panic!("[nd_textures] {} is missing: run tools/textures/textures.py or check out with git-lfs", root.display());
    };
    let mut pointers = Vec::new();
    for set in sets.flatten() {
        let Ok(files) = std::fs::read_dir(set.path()) else { continue };
        println!("cargo:rerun-if-changed={}", set.path().display());
        for f in files.flatten() {
            let p = f.path();
            if p.extension().is_some_and(|e| e == "dds") {
                println!("cargo:rerun-if-changed={}", p.display());
                let mut head = [0u8; 23];
                let read = std::fs::File::open(&p).and_then(|mut f| f.read_exact(&mut head));
                if read.is_ok() && &head == b"version https://git-lfs" {
                    pointers.push(p.display().to_string());
                }
            }
        }
    }
    if !pointers.is_empty() {
        panic!(
            "[nd_textures] {} texture file(s) are Git LFS pointers, not images (e.g. {}). Install git-lfs and run `git lfs pull` in this checkout.",
            pointers.len(),
            pointers[0]
        );
    }
}
