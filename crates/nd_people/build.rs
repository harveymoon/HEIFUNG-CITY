//! [r45-people] Fail the build when the people files are Git LFS pointer
//! files (a checkout without git-lfs, or with GIT_LFS_SKIP_SMUDGE), as
//! `nd_textures` does for the texture sets.

use std::io::Read;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/people");
    println!("cargo:rerun-if-changed={}", root.display());
    let Ok(files) = std::fs::read_dir(&root) else {
        panic!("[nd_people] {} is missing: run tools/people/people.py or check out with git-lfs", root.display());
    };
    for p in files.flatten().map(|f| f.path()) {
        println!("cargo:rerun-if-changed={}", p.display());
        let mut head = [0u8; 23];
        let read = std::fs::File::open(&p).and_then(|mut f| f.read_exact(&mut head));
        if read.is_ok() && &head == b"version https://git-lfs" {
            panic!("[nd_people] {} is a Git LFS pointer, not data. Install git-lfs and run `git lfs pull` in this checkout.", p.display());
        }
    }
}
