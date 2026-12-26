//! The shared surface materials and their tiling textures, and the scene set-up.
//!
//! [refactor/app] Split out of `render.rs`.

use super::dds::{bc_supported, dds_image};
use super::*;

#[derive(Resource)]
pub(super) struct Materials {
    /// One material per [`Surface`], indexed by `Surface::index()`.
    pub(super) surfaces: Vec<Handle<StandardMaterial>>,
    /// The plain citizen tint from before looks (`ND_PLAIN_PEOPLE=1`).
    pub(super) citizen: Handle<StandardMaterial>,
    pub(super) citizen_spotlight: Handle<StandardMaterial>,
    pub(super) citizen_selected: Handle<StandardMaterial>,
    pub(super) citizen_mesh: Handle<Mesh>,
    pub(super) bike_mesh: Handle<Mesh>,
    pub(super) car_bodies: Vec<Handle<StandardMaterial>>,
    pub(super) loco_mesh: Handle<Mesh>,
    pub(super) coach_mesh: Handle<Mesh>,
    pub(super) wagon_mesh: Handle<Mesh>,
    pub(super) signal_green: Handle<StandardMaterial>,
    pub(super) signal_red: Handle<StandardMaterial>,
    pub(super) signal_mesh: Handle<Mesh>,
    pub(super) ped_walk: Handle<StandardMaterial>,
    pub(super) ped_stop: Handle<StandardMaterial>,
    pub(super) overlay: Handle<StandardMaterial>,
    /// The surface streets seen from the underground view: faint, see-through.
    pub(super) ghost_road: Handle<StandardMaterial>,
    /// [r34-builders] A cab's clear glass (a crane's, an excavator's): the
    /// operator inside shows through.
    pub(super) cab_glass: Handle<StandardMaterial>,
    /// Building glow: the glow material with window lights switched by
    /// occupancy (see `lights`).
    pub(super) windows: Handle<lights::WindowMaterial>,
    /// The lit share of every building, one texel each.
    pub(super) lit: Handle<Image>,
    /// [r12-grime] The weathering copy of each lit surface's material, by
    /// `Surface::index()` (`weathering`).
    pub(super) weather: Vec<Option<Handle<weathering::WeatherMaterial>>>,
    /// [r43-land] The land's own (`weathering::LandGround`).
    pub(super) land: Option<Handle<weathering::WeatherMaterial>>,
}

impl Materials {
    pub(super) fn surface(&self, s: Surface) -> Handle<StandardMaterial> {
        self.surfaces[s.index()].clone()
    }
    pub(super) fn glow(&self) -> Handle<StandardMaterial> {
        self.surface(Surface::Glow)
    }

    /// Placeholder handles except the two the material swapper reads.
    #[cfg(test)]
    pub(super) fn for_test(overlay: Handle<StandardMaterial>, windows: Handle<lights::WindowMaterial>) -> Self {
        Self {
            surfaces: Vec::new(),
            citizen: default(),
            citizen_spotlight: default(),
            citizen_selected: default(),
            citizen_mesh: default(),
            bike_mesh: default(),
            car_bodies: Vec::new(),
            loco_mesh: default(),
            coach_mesh: default(),
            wagon_mesh: default(),
            signal_green: default(),
            signal_red: default(),
            signal_mesh: default(),
            ped_walk: default(),
            ped_stop: default(),
            overlay,
            ghost_road: default(),
            cab_glass: default(),
            windows,
            lit: default(),
            weather: Vec::new(),
            land: None,
        }
    }
}

/// [r36-tex] The code the city's `pbr_fragment` reads for a surface's
/// anti-tiling (`nd_procgen::anti_tiling`), riding in the parallax step
/// count (only read with a depth map; the surfaces have none): 0xA5 in the
/// top byte, the warp in tiles (x255) in byte 1, the macro strength (x255)
/// in byte 0. `ND_MACRO_VARY=0` turns the macro variation off (for
/// before/after shots, as since r19). [r36-ground] Byte 2 carries the
/// surface's marks ([`surface_marks`]).
pub(super) fn surface_code(s: Surface) -> u32 {
    let (warp, mac) = nd_procgen::anti_tiling(s);
    let mac = if std::env::var("ND_MACRO_VARY").is_ok_and(|v| v == "0") { 0.0 } else { mac };
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    0xA5 << 24 | surface_marks(s) << 16 | q(warp) << 8 | q(mac)
}

/// [r36-ground] Marks the city's `pbr_fragment` draws over a surface's set
/// (byte 2 of [`surface_code`]): bits 0-1 the pattern ([`MARK_MULLIONS`]: a
/// curtain wall's frame grid in metres; [`MARK_JOINTS`]: the slab set's own
/// joints, drawn crisp so they survive the mips), bit 2 [`MARK_STAINS`]
/// (oil drips and tyre marks on flat paved ground), bit 3 [`MARK_SEALS`]
/// (old asphalt's tar-sealed cracks and patches), bits 4-7 how wet it is
/// (puddles in hollows: [`with_wetness`], set by `street_look::sync_wet_roads`).
pub(super) fn surface_marks(s: Surface) -> u32 {
    use Surface::*;
    match s {
        Glass => MARK_MULLIONS,
        Paving | WornPaving => MARK_JOINTS,
        Asphalt | Paint | Pavers | Concrete | WornConcrete => MARK_STAINS,
        WornAsphalt => MARK_STAINS | MARK_SEALS,
        Dirt | Foliage | Lawn | Leaves => MARK_PLANTS,
        _ => 0,
    }
}

pub(super) const MARK_MULLIONS: u32 = 1;
pub(super) const MARK_JOINTS: u32 = 2;
/// [r43-light] Grass and leaves: their greens calmed (`nd_plant_color`).
pub(super) const MARK_PLANTS: u32 = 3;
pub(super) const MARK_STAINS: u32 = 4;
pub(super) const MARK_SEALS: u32 = 8;

/// [r36-ground] A surface's code with its wetness (0..1, in sixteenths) in
/// the marks' top bits: the shader lays puddles in the ground's hollows.
pub(super) fn with_wetness(code: u32, wet: f32) -> u32 {
    let w = (wet.clamp(0.0, 1.0) * 15.0).round() as u32;
    (code & !(0xF0 << 16)) | w << 20
}

/// [r36-tex] Register the city's copy of Bevy's `pbr_fragment` (the
/// surfaces' anti-tiling and macro variation: `pbr_fragment_city.wgsl`)
/// under Bevy's own path, as `clouds::register_pbr_functions` does for the
/// PBR functions, and reload it.
pub(super) fn register_pbr_fragment(app: &mut App) {
    let path = "bevy_pbr/render/pbr_fragment.wgsl";
    if let Some(reg) = app.world().get_resource::<bevy::asset::io::embedded::EmbeddedAssetRegistry>() {
        reg.insert_asset(std::path::PathBuf::new(), std::path::Path::new(path), PBR_FRAGMENT_CITY.as_bytes());
    }
    if let Some(server) = app.world().get_resource::<AssetServer>() {
        server.reload(format!("embedded://{path}"));
    }
}

const PBR_FRAGMENT_CITY: &str = include_str!("pbr_fragment_city.wgsl");

/// [r36-tex] The albedo is stored at a mean of 0.5 linear; this brings it
/// back to the brightness the palette's vertex colours were tuned against.
pub(super) const ALBEDO_GAIN: f32 = 1.45;

/// How much of the light a surface throws straight back (Bevy's `reflectance`) at
/// wetness `wet` (0..1).
pub(super) fn reflectance(s: Surface, wet: f32) -> f32 {
    let dry: f32 = match s.base() {
        // [r46-bends] The photo of cracked asphalt has a deep relief: a low sun
        // glinted in it like on the bottom of a pool.
        _ if s == Surface::WornAsphalt => 0.14,
        Surface::Glass => 0.6,
        // [r45-homes] Grass and earth do not shine: the sun lay on the
        // airport's grass like on a sheet of plastic.
        Surface::Lawn | Surface::Dirt | Surface::Soil | Surface::Mulch => 0.14,
        _ => 0.4,
    };
    dry + (0.4 - dry).max(0.0) * wet
}

/// [r36-tex] The material of a lit surface: its texture set's colour,
/// normal and occlusion/roughness maps, tiled at the set's real size.
/// A city surface must never get a `depth_map`: its parallax step count is
/// not a step count but the anti-tiling code ([`surface_code`]) the city's
/// `pbr_fragment` reads, and with a depth map Bevy would relief-map with it.
pub(super) fn surface_material(s: Surface, set: &nd_textures::Set, imgs: &SetImages) -> StandardMaterial {
    let aspect = nd_textures::parse(set.albedo).map_or(1.0, |d| d.height as f32 / d.width as f32);
    let m = StandardMaterial {
        base_color: Color::linear_rgb(ALBEDO_GAIN, ALBEDO_GAIN, ALBEDO_GAIN),
        base_color_texture: Some(imgs.albedo.clone()),
        normal_map_texture: Some(imgs.normal.clone()),
        metallic_roughness_texture: Some(imgs.orm.clone()),
        occlusion_texture: Some(imgs.orm.clone()),
        perceptual_roughness: s.roughness_scale(),
        metallic: s.metallic(),
        reflectance: reflectance(s, 0.0),
        uv_transform: Affine2::from_scale(Vec2::new(1.0 / set.tile, 1.0 / (set.tile * aspect))),
        parallax_mapping_method: bevy::pbr::ParallaxMappingMethod::Relief { max_steps: surface_code(s) },
        ..default()
    };
    // [r36-ground] (review r36-tex 6) Checked where the material is made.
    debug_assert!(m.depth_map.is_none(), "a city surface with a depth map would relief-map with the anti-tiling code");
    m
}

/// [r36-tex] A texture set's three maps on the GPU.
#[derive(Clone)]
pub(super) struct SetImages {
    pub(super) albedo: Handle<Image>,
    pub(super) normal: Handle<Image>,
    pub(super) orm: Handle<Image>,
}

impl SetImages {
    pub(super) fn of(set: &nd_textures::Set, images: &mut Assets<Image>, bc: bool) -> Self {
        let mut add = |bytes: &[u8]| {
            let mut img = dds_image(bytes, bc);
            // [r46-trees] The leaf cards are cut to what these mips show.
            if let (true, ImageSampler::Descriptor(d)) = (nd_procgen::texture_set(Surface::Leaves) == Some(set.name), &mut img.sampler) {
                d.lod_max_clamp = nd_procgen::leaf_outline::LAST_MIP as f32;
            }
            images.add(img)
        };
        Self { albedo: add(set.albedo), normal: add(set.normal), orm: add(set.orm) }
    }
}

pub(super) fn setup(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut window_materials: ResMut<Assets<lights::WindowMaterial>>,
    mut weather_materials: ResMut<Assets<weathering::WeatherMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    assets: Res<GameAssets>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
) {
    let pal = &assets.palette;
    let unlit = |c: [f32; 3]| StandardMaterial { base_color: Color::linear_rgb(c[0], c[1], c[2]), unlit: true, ..default() };

    // [r36-tex] Surface materials from the texture sets (one GPU copy of a
    // set however many surfaces wear it).
    let bc = bc_supported(device.as_deref());
    if !bc {
        warn!("[r36-tex] the GPU has no BC texture support: decoding the texture sets to RGBA8");
    }
    let mut by_set: HashMap<&'static str, SetImages> = HashMap::new();
    let mut surfaces = Vec::with_capacity(Surface::ALL.len());
    for s in Surface::ALL {
        let mat = match nd_procgen::texture_set(s).and_then(nd_textures::get) {
            Some(set) => {
                let imgs = by_set.entry(set.name).or_insert_with(|| SetImages::of(set, &mut images, bc)).clone();
                let mut m = surface_material(s, set, &imgs);
                // [r36-trees] Leaves alpha-tested and lit through, bark rough.
                foliage::tune(s, &mut m);
                m
            }
            None => StandardMaterial { base_color: Color::WHITE, unlit: true, ..default() },
        };
        surfaces.push(materials.add(mat));
    }
    let ground = weathering::GroundSets::new(&mut images, bc);

    let citizen = materials.add(unlit(pal.citizen));
    let citizen_spotlight = materials.add(unlit(pal.citizen_spotlight));
    let citizen_selected = materials.add(unlit([8.0, 8.0, 8.0]));
    let citizen_mesh = {
        let mut m = MeshData::default();
        // [sc-people] The plain stand-in at the figures' scale-1 size (crown
        // 1.76 m, 0.46 m over the shoulders, a 0.17 x 0.24 m head): it was
        // 0.5 m wide with a 0.25 m cube for a head.
        m.boxed(Vec3::new(0.0, 0.42, 0.0), Vec3::new(0.32, 0.84, 0.26), 0.0, [0.45, 0.45, 0.5, 1.0]);
        m.boxed(Vec3::new(0.0, 1.14, 0.0), Vec3::new(0.46, 0.64, 0.26), 0.0, [1.0, 1.0, 1.0, 1.0]);
        m.boxed(Vec3::new(0.0, 1.64, 0.0), Vec3::new(0.21, 0.24, 0.17), 0.0, [1.3, 1.2, 1.1, 1.0]);
        meshes.add(shared_mesh(&m, false))
    };
    let bike_mesh = {
        let mut m = MeshData::default();
        // wheels, frame, seated rider
        // [sc-people] As the rider figure: wheels 1.06 m apart, the bars
        // 1.12 m up, the crown 1.83 m (it was 1.95).
        for x in [-0.53f32, 0.53] {
            m.boxed(Vec3::new(x, 0.34, 0.0), Vec3::new(0.68, 0.68, 0.06), 0.0, [0.1, 0.1, 0.1, 1.0]);
        }
        m.boxed(Vec3::new(0.0, 0.6, 0.0), Vec3::new(1.06, 0.06, 0.06), 0.0, [0.6, 0.6, 0.65, 1.0]);
        m.boxed(Vec3::new(0.35, 0.89, 0.0), Vec3::new(0.06, 0.48, 0.48), 0.0, [0.6, 0.6, 0.65, 1.0]);
        m.boxed(Vec3::new(-0.15, 0.95, 0.0), Vec3::new(0.4, 0.5, 0.26), 0.0, [0.45, 0.45, 0.5, 1.0]);
        m.boxed(Vec3::new(-0.2, 1.3, 0.0), Vec3::new(0.4, 0.5, 0.3), 0.0, [1.0, 1.0, 1.0, 1.0]);
        m.boxed(Vec3::new(-0.15, 1.71, 0.0), Vec3::new(0.21, 0.24, 0.17), 0.0, [1.3, 1.2, 1.1, 1.0]);
        meshes.add(shared_mesh(&m, false))
    };
    let car_bodies = pal
        .car_colors
        .iter()
        .map(|&c| materials.add(StandardMaterial { base_color: Color::linear_rgb(c[0], c[1], c[2]), perceptual_roughness: 0.35, metallic: 0.6, ..default() }))
        .collect();
    let rail_wheels = |m: &mut MeshData, len: f32| {
        for x in [-len * 0.35, len * 0.35] {
            for s in [-1.0f32, 1.0] {
                m.boxed(Vec3::new(x, 0.5, s * 0.75), Vec3::new(2.6, 0.7, 0.3), 0.0, [0.1, 0.1, 0.1, 1.0]);
            }
        }
    };
    let loco_mesh = {
        let mut m = MeshData::default();
        m.boxed(Vec3::new(0.0, 2.1, 0.0), Vec3::new(17.4, 2.6, 2.8), 0.0, [1.0, 1.0, 1.0, 1.0]);
        m.boxed(Vec3::new(5.5, 3.7, 0.0), Vec3::new(5.0, 0.8, 2.6), 0.0, [0.2, 0.22, 0.25, 1.0]);
        m.boxed(Vec3::new(7.5, 2.6, 0.0), Vec3::new(1.2, 1.4, 2.5), 0.0, [0.14, 0.17, 0.2, 1.0]);
        m.boxed(Vec3::new(8.8, 1.1, 0.0), Vec3::new(0.6, 0.6, 2.4), 0.0, [0.9, 0.2, 0.1, 1.0]);
        m.boxed(Vec3::new(-2.0, 3.6, 0.0), Vec3::new(9.0, 0.5, 2.0), 0.0, [0.3, 0.3, 0.32, 1.0]);
        rail_wheels(&mut m, 17.0);
        meshes.add(shared_mesh(&m, true))
    };
    // [sc-vehicles] A 20 m commuter coach (the Japanese standard: JR E233,
    // 19.5 m body, 20 m over the couplers, 2.95 m wide); the sim spaces
    // coaches 19 m plus a 1.2 m coupling. It was drawn 18.4 m long.
    let coach_mesh = {
        let mut m = MeshData::default();
        m.boxed(Vec3::new(0.0, 2.1, 0.0), Vec3::new(19.5, 2.6, 2.8), 0.0, [1.0, 1.0, 1.0, 1.0]);
        m.boxed(Vec3::new(0.0, 2.6, 0.0), Vec3::new(18.9, 0.9, 2.86), 0.0, [0.14, 0.17, 0.2, 1.0]);
        m.boxed(Vec3::new(0.0, 3.5, 0.0), Vec3::new(19.1, 0.3, 2.4), 0.0, [0.5, 0.5, 0.52, 1.0]);
        rail_wheels(&mut m, 19.5);
        meshes.add(shared_mesh(&m, true))
    };
    let wagon_mesh = {
        let mut m = MeshData::default();
        // [r4] (K33) A container flat: the deck and its twistlock pins; the
        // boxes it carries are their own entities (`freight`), lifted off
        // and on at the yards.
        m.boxed(Vec3::new(0.0, 1.0, 0.0), Vec3::new(13.6, 0.5, 2.7), 0.0, [0.2, 0.2, 0.22, 1.0]);
        for x in [-6.1f32, -0.05, 0.05, 6.1] {
            for z in [-1.15f32, 1.15] {
                m.boxed(Vec3::new(x, 1.3, z), Vec3::new(0.16, 0.12, 0.16), 0.0, [0.5, 0.42, 0.1, 1.0]);
            }
        }
        m.boxed(Vec3::new(6.65, 1.7, 0.0), Vec3::new(0.25, 0.9, 2.6), 0.0, [0.2, 0.2, 0.22, 1.0]);
        rail_wheels(&mut m, 13.0);
        meshes.add(shared_mesh(&m, true))
    };
    let overlay = materials.add(StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let ghost_road = materials.add(StandardMaterial { base_color: Color::linear_rgba(0.55, 0.75, 1.3, 0.2), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    let lit = images.add(lights::lit_image());
    let windows = window_materials.add(lights::WindowMaterial {
        base: StandardMaterial { base_color: Color::WHITE, unlit: true, ..default() },
        extension: lights::WindowLights { lit: lit.clone(), clock: Vec4::ZERO, cut: default() },
    });
    let signal_green = materials.add(unlit(pal.signal_green));
    let signal_red = materials.add(unlit(pal.signal_red));
    let ped_walk = materials.add(unlit([0.85, 0.95, 1.0]));
    let ped_stop = materials.add(unlit([1.0, 0.42, 0.06]));
    let signal_mesh = {
        let mut m = MeshData::default();
        m.boxed(Vec3::ZERO, Vec3::new(0.08, 0.26, 0.26), 0.0, [1.0, 1.0, 1.0, 1.0]);
        meshes.add(shared_mesh(&m, false))
    };
    let weather = weathering::make_materials(&surfaces, &materials, &mut weather_materials, &ground);
    let land = weathering::land_material(&weather, &mut weather_materials);
    let cab_glass = materials.add(StandardMaterial { base_color: Color::linear_rgba(0.32, 0.42, 0.46, 0.28), perceptual_roughness: 0.08, reflectance: 0.6, alpha_mode: AlphaMode::Blend, ..default() });
    commands.insert_resource(Materials {
        weather,
        land,
        surfaces,
        citizen,
        citizen_spotlight,
        citizen_selected,
        citizen_mesh,
        bike_mesh,
        car_bodies,
        loco_mesh,
        coach_mesh,
        wagon_mesh,
        signal_green,
        signal_red,
        signal_mesh,
        ped_walk,
        ped_stop,
        overlay,
        ghost_road,
        cab_glass,
        windows,
        lit,
    });

    commands.insert_resource(GlobalAmbientLight { color: Color::linear_rgb(0.35, 0.45, 0.9), brightness: 70.0, ..default() });
    commands.spawn((
        DirectionalLight { color: Color::linear_rgb(0.45, 0.55, 1.0), illuminance: 700.0, shadow_maps_enabled: sun_shadows(), ..default() },
        daylight::sun_cascades(None, look::Quality::High),
        Transform::from_xyz(300.0, 500.0, -200.0).looking_at(Vec3::ZERO, Vec3::Y),
        SunTag,
    ));
}

/// [r20-scene] (PD14) `ND_SHADOWS=0` starts the game with the sun's shadow
/// maps off, for an A/B of the shadow passes' GPU cost (Bevy 0.19 puts no
/// GPU timestamp round them, so `frame_stats.gpu` cannot see them).
fn sun_shadows() -> bool {
    std::env::var("ND_SHADOWS").map_or(true, |v| v != "0")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r36-tex] Every lit surface wears an embedded set; a surface with
    /// any metalness wears a metal set (its `orm` blue is metalness, not
    /// height); the ground's sets can share one texture array.
    #[test]
    fn every_surface_wears_an_embedded_set() {
        for s in Surface::ALL {
            let Some(name) = nd_procgen::texture_set(s) else {
                assert!(s.is_glow(), "{s:?}");
                continue;
            };
            let set = nd_textures::get(name).unwrap_or_else(|| panic!("{s:?}: set {name} not embedded"));
            assert!(s.metallic() == 0.0 || set.metal, "{s:?} is metallic but {name} keeps height in orm.b");
            let code = surface_code(s);
            assert_eq!(code >> 24, 0xA5, "{s:?}");
        }
        let first = nd_textures::parse(nd_textures::get(nd_procgen::GROUND_SETS[0]).unwrap().albedo).unwrap();
        for name in nd_procgen::GROUND_SETS {
            let d = nd_textures::parse(nd_textures::get(name).expect(name).albedo).unwrap();
            assert_eq!((d.width, d.height, d.mips), (first.width, first.height, first.mips), "{name}");
        }
    }

    /// [r36-tex] A set's maps become images of the right format, with every
    /// mip; without BC support they are decoded to the same layout.
    #[test]
    fn set_images_carry_their_mips_in_both_paths() {
        let set = nd_textures::get("brick").unwrap();
        for bc in [true, false] {
            let img = dds_image(set.albedo, bc);
            let d = nd_textures::parse(set.albedo).unwrap();
            assert_eq!(img.texture_descriptor.mip_level_count, d.mips);
            let want: usize = (0..d.mips).map(|m| ((d.width >> m).max(1) * (d.height >> m).max(1)) as usize).sum::<usize>() * 4;
            if !bc {
                assert_eq!(img.data.as_ref().unwrap().len(), want);
            }
            let n = dds_image(set.normal, bc);
            assert_eq!(n.texture_descriptor.format, if bc { TextureFormat::Bc5RgUnorm } else { TextureFormat::Rg8Unorm });
        }
        let arr = crate::render::dds::dds_layers(&nd_procgen::GROUND_SETS.map(|n| nd_textures::parse(nd_textures::get(n).unwrap().orm).unwrap()), true);
        assert_eq!(arr.texture_descriptor.size.depth_or_array_layers, nd_procgen::GROUND_SETS.len() as u32);
    }

    /// [r36-tex] The city's copy of Bevy's `pbr_fragment` keeps Bevy's
    /// module path and carries the three marked changes.
    #[test]
    fn the_city_pbr_fragment_is_patched() {
        assert!(PBR_FRAGMENT_CITY.starts_with("#define_import_path bevy_pbr::pbr_fragment"));
        for part in ["fn nd_macro(", "fn nd_code_of(", "let nd_warp", "let nd_k"] {
            assert!(PBR_FRAGMENT_CITY.contains(part), "{part}");
        }
    }

    /// [r36-ground] The marks' WGSL (the noise, `nd_lines`, `nd_blob`,
    /// `nd_marks`) parses and validates with a fragment that calls it for
    /// every mark, and the code carries each surface's marks and wetness.
    #[test]
    fn the_marks_validate_and_ride_in_the_code() {
        let from = PBR_FRAGMENT_CITY.find("fn nd_hash(").expect("nd_hash");
        let to = PBR_FRAGMENT_CITY.find("// [r36-tex] The city code of a material").expect("code block");
        let marks_from = PBR_FRAGMENT_CITY.find("struct NdMarks").expect("marks");
        let marks_to = marks_from + PBR_FRAGMENT_CITY[marks_from..].find("// [r36-tex] end").expect("marks end");
        let src = format!(
            "{}{}
@fragment fn main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {{
    var c = vec3(0.0);
    for (var k = 1u; k < 256u; k = k * 2u) {{
        let m = nd_marks(k | 0xF0u, p.xy, p.yx, p.xyz, vec3(0.0, 1.0, 0.0));
        c += m.tint * m.rough + vec3(m.flat);
    }}
    return vec4(c, 1.0);
}}",
            &PBR_FRAGMENT_CITY[from..to],
            &PBR_FRAGMENT_CITY[marks_from..marks_to]
        );
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).expect("valid");
        let marks = |s: Surface| (surface_code(s) >> 16) & 0xff;
        assert_eq!(marks(Surface::Glass), MARK_MULLIONS);
        assert_eq!(marks(Surface::Paving), MARK_JOINTS);
        assert_eq!(marks(Surface::WornAsphalt), MARK_STAINS | MARK_SEALS);
        assert_eq!(marks(Surface::Brick), 0);
        // [r43-light] Everything green goes through the one plant color.
        for s in [Surface::Dirt, Surface::Lawn, Surface::Foliage, Surface::Leaves] {
            assert_eq!(marks(s) & 3, MARK_PLANTS, "{s:?}");
        }
        assert!(PBR_FRAGMENT_CITY.contains("pbr_functions::nd_plant_color(pbr_input.material.base_color.rgb)"));
        assert_eq!(surface_code(Surface::Brick) >> 24, 0xA5);
        let wet = with_wetness(surface_code(Surface::Asphalt), 1.0);
        assert_eq!((wet >> 20) & 15, 15);
        assert_eq!(with_wetness(wet, 0.0), surface_code(Surface::Asphalt));
    }

    /// [r45-crew] Between two models of a thing TAA sees each pixel show both in
    /// their right shares: the pattern of `visibility_range_dither` moves with the
    /// eight jitters, and the two models never leave a pixel empty or fill it twice.
    #[test]
    fn a_changeover_is_a_dissolve() {
        let s = include_str!("pbr_functions_city.wgsl");
        for part in ["view_bindings::view.clip_from_view[2].xy * view_bindings::view.viewport.zw * 0.5", "moved == 0 && jitter.y > 0.1", "(threshold + 16 + moved) & 15"] {
            assert!(s.contains(part), "{part}");
        }
        // Bevy's `prepare_taa_jitter`; its y turns over on the way to the view.
        let sixth = 1.0f32 / 6.0;
        let jitters = [(0.0f32, 0.0f32), (0.0, -sixth), (-0.25, sixth), (0.25, -0.3888889), (-0.375, -0.0555556), (0.125, 0.2777778), (-0.125, -0.2777778), (0.375, 0.0555556)];
        for level in 1..16 {
            for still in 0..16 {
                let mut shown = 0;
                for (x, y) in jitters {
                    let moved = (x * 16.0).round() as i32;
                    let moved = if moved == 0 && -y > 0.1 { 8 } else { moved };
                    let threshold = (still + 16 + moved) & 15;
                    let going = level + threshold < 16;
                    let coming = 1 + (level - 16) + threshold > 0;
                    assert!(going != coming, "level {level}, threshold {threshold}");
                    shown += going as i32;
                }
                let want = 8.0 * (16 - level) as f32 / 16.0;
                assert!((shown as f32 - want).abs() <= 0.5, "level {level}, pixel {still}: {shown} of 8 frames, wanted {want}");
            }
        }
    }

    /// [r45-crew] Oil, patches and tar seams on a dry street are dark, not white:
    /// none is so much smoother than the asphalt that it mirrors the sun.
    #[test]
    fn dry_marks_do_not_mirror_the_sun() {
        let from = PBR_FRAGMENT_CITY.find("// Oil drips: one blob").expect("the stains");
        let to = from + PBR_FRAGMENT_CITY[from..].find("let wet = ").expect("the rain's part");
        let rough: Vec<f32> = PBR_FRAGMENT_CITY[from..to]
            .split("o.rough *= mix(1.0, ")
            .skip(1)
            .map(|s| s.split(',').next().unwrap().trim().parse().expect("a number"))
            .collect();
        assert_eq!(rough.len(), 3, "oil, patches, seams: {rough:?}");
        assert!(rough.iter().all(|r| (0.8..1.0).contains(r)), "{rough:?}");
    }

    /// [r43-light] No plant is louder than the rule allows, whatever green its
    /// builder tinted it (the numbers read from the shader): a campus lawn's
    /// pure green comes out about as calm as the open grass.
    #[test]
    fn loud_greens_are_calmed_to_the_same_level() {
        let s = include_str!("pbr_functions_city.wgsl");
        let num = |name: &str| -> f32 {
            let at = s.find(&format!("const {name}: f32 = ")).unwrap() + format!("const {name}: f32 = ").len();
            s[at..].split(';').next().unwrap().parse().unwrap()
        };
        let (calm, loudest) = (num("ND_PLANT_CALM"), num("ND_PLANT_LOUD"));
        let over = |c: [f32; 3]| (c[1] - c[0].max(c[2])) / c[1];
        let calmed = |c: [f32; 3]| {
            let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let k = calm.max(1.0 - loudest / over(c));
            [0, 1, 2].map(|i| c[i] + (l * [1.04, 1.02, 0.62][i] - c[i]) * k)
        };
        for c in [[0.14, 0.30, 0.10], [0.12, 0.34, 0.09], [0.22, 0.34, 0.18]] {
            // [r44-tidy] Fixed limits, not the shader's own numbers: a green
            // half to two thirds louder than its red comes down to a quarter.
            assert!(over(c) > 0.3 && over(calmed(c)) < 0.25, "{c:?} -> {}", over(calmed(c)));
            assert!(over(calmed(c)) > 0.05, "still green: {c:?}");
        }
        assert!(s.contains("max(ND_PLANT_CALM, 1.0 - ND_PLANT_LOUD / max(loud, 1e-4))"));
    }

    /// [r45-crew] A Mac's graphics take at most 16 samplers in one shader, and a
    /// material with more does not come up there at all. The camera brings 4 (two
    /// for shadows, the transmission texture, the sky's light), Bevy's own
    /// `StandardMaterial` 6: what ours add has to fit beside them.
    #[test]
    fn every_material_fits_into_a_macs_sixteen_samplers() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/render");
        let (mut materials, mut most) = (0, 0);
        for file in std::fs::read_dir(dir).expect("src/render").flatten().map(|d| d.path()).filter(|p| p.extension().is_some_and(|e| e == "rs")) {
            let text = std::fs::read_to_string(&file).expect("a source file");
            let mut lines = text.lines();
            while let Some(l) = lines.next() {
                if !l.starts_with("#[derive(") || !l.contains("AsBindGroup") {
                    continue;
                }
                let own = lines.by_ref().take_while(|l| *l != "}").filter(|l| l.trim_start().starts_with("#[sampler(")).count();
                assert!(own <= 16 - 4 - 6, "{}: a material with {own} samplers of its own", file.display());
                materials += 1;
                most = most.max(own);
            }
        }
        assert!(materials >= 10 && most >= 3, "the scan finds them: {materials} materials, at most {most} samplers");
    }

    /// [r36-tex] The fork with its marked blocks (`// [r36-tex]` to
    /// `// [r36-tex] end`) taken out is, line for line, the `pbr_fragment.wgsl`
    /// of the bevy_pbr in Cargo.lock, so a Bevy upgrade fails here instead of
    /// quietly drawing with an old fragment shader (or misreading the code).
    #[test]
    fn the_city_pbr_fragment_is_bevys_plus_marked_blocks() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let lock = std::fs::read_to_string(root.join("Cargo.lock")).expect("Cargo.lock");
        let ver = lock
            .split("[[package]]")
            .find(|p| p.contains("name = \"bevy_pbr\""))
            .and_then(|p| p.lines().find_map(|l| l.strip_prefix("version = \"")))
            .map(|v| v.trim_end_matches('"').to_string())
            .expect("bevy_pbr in Cargo.lock");
        let home = std::env::var_os("CARGO_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| std::path::PathBuf::from(h).join(".cargo"))).expect("cargo home");
        let upstream = std::fs::read_dir(home.join("registry/src"))
            .expect("cargo registry")
            .flatten()
            .map(|d| d.path().join(format!("bevy_pbr-{ver}/src/render/pbr_fragment.wgsl")))
            .find(|p| p.exists())
            .unwrap_or_else(|| panic!("bevy_pbr {ver}'s pbr_fragment.wgsl is not in the cargo registry"));
        let upstream = std::fs::read_to_string(upstream).unwrap();
        let mut fork = Vec::new();
        let mut inside = false;
        for l in PBR_FRAGMENT_CITY.lines() {
            let t = l.trim();
            if inside {
                inside = t != "// [r36-tex] end";
            } else if t.starts_with("// [r36-tex]") {
                inside = t != "// [r36-tex] end";
            } else {
                fork.push(l.trim_end());
            }
        }
        assert!(!inside, "a [r36-tex] block has no end marker");
        let bevy: Vec<&str> = upstream.lines().map(str::trim_end).collect();
        let first = fork.iter().zip(&bevy).position(|(a, b)| a != b).unwrap_or(fork.len().min(bevy.len()));
        assert!(
            fork == bevy,
            "pbr_fragment_city.wgsl outside its [r36-tex] blocks differs from bevy_pbr {ver} at line {} (fork {:?}, bevy {:?}): copy Bevy's new file and redo the marked parts",
            first + 1,
            fork.get(first),
            bevy.get(first)
        );
    }
}
