//! Embeds the HEIFUNG://CITY icon and version details (product name, file
//! description, version) in the Windows exe, so Explorer, the taskbar and the
//! file's Properties show them before the game sets its window icon, and the
//! manifest ([`MANIFEST`]). Without a resource compiler the build stops: an exe
//! without the manifest plays, but slower.

/// [r38-load] The game runs on Windows' segment heap. On the default heap,
/// what a load leaves behind scatters every later copy of the city through
/// gigabytes of holes: a city of 28,000 at 16x drew a frame in 39-62 ms on
/// average (worse the less memory the load peaked at), 26-27 on this one.
/// (Windows before 10 version 2004 ignores it.)
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
</assembly>
"#;

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let ico = std::path::Path::new(&manifest).join("../../assets/brand/icon.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets it"));
    let rc = out.join("icon.rc");
    let xml = out.join("heifung_city.manifest");
    std::fs::write(&xml, MANIFEST).expect("write the manifest");
    let shown = |p: std::path::PathBuf| p.canonicalize().unwrap_or(p).display().to_string().replace(std::path::MAIN_SEPARATOR, "/").trim_start_matches("//?/").to_string();
    // (24: RT_MANIFEST.)
    std::fs::write(&rc, format!("1 ICON \"{}\"\n1 24 \"{}\"\n{}", shown(ico), shown(xml), version_info())).expect("write icon.rc");
    embed_resource::compile(&rc, embed_resource::NONE).manifest_required().expect("a resource compiler (rc.exe of the Windows SDK) to embed the icon and the manifest");
}

/// The VERSIONINFO block: the game's name as the player sees it (the crate
/// names stay internal). `BIN` matches `[[bin]] name` in Cargo.toml.
fn version_info() -> String {
    const NAME: &str = "HEIFUNG://CITY";
    const BIN: &str = "heifung_city";
    let v = std::env::var("CARGO_PKG_VERSION").expect("cargo sets it");
    let mut n = v.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let (a, b, c) = (n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0));
    format!(
        "1 VERSIONINFO\nFILEVERSION {a},{b},{c},0\nPRODUCTVERSION {a},{b},{c},0\nFILEOS 0x40004\nFILETYPE 0x1\nBEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904B0\"\n    BEGIN\n      VALUE \"FileDescription\", \"{NAME}\"\n      VALUE \"ProductName\", \"{NAME}\"\n      VALUE \"InternalName\", \"{BIN}\"\n      VALUE \"OriginalFilename\", \"{BIN}.exe\"\n      VALUE \"FileVersion\", \"{v}\"\n      VALUE \"ProductVersion\", \"{v}\"\n    END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x409, 1200\n  END\nEND\n"
    )
}
