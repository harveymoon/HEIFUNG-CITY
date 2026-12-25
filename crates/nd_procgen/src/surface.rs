//! Material buckets. Every primitive a generator emits goes into the mesh for
//! one `Surface`; the renderer gives each surface its own texture set
//! ([r36-tex] a CC0 photo-scanned colour, normal and roughness/occlusion set:
//! `textures::texture_set`). Vertex colours still carry the hue, so the same
//! brick texture serves red brick, painted brick and soot-black brick.

use crate::mesh::MeshData;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Surface {
    /// Board-formed concrete with tie holes and streaks.
    Concrete,
    /// Smooth render with hairline cracks.
    Plaster,
    /// Running-bond brick.
    Brick,
    /// Large irregular ashlar blocks.
    Stone,
    /// Composite cladding panels with seams and fixings.
    Panel,
    /// Corrugated or ribbed sheet metal.
    Metal,
    /// Heavily corroded steel.
    Rust,
    /// Curtain-wall glazing with mullions.
    Glass,
    /// Rough planks.
    Wood,
    /// Woven tarpaulin.
    Tarp,
    /// Road surface.
    Asphalt,
    /// Paving slabs.
    Paving,
    /// Bare packed earth and gravel.
    Dirt,
    /// Leaves.
    Foliage,
    /// Matte painted or plastic parts: frames, poles, grilles.
    Matte,
    /// Unlit emissive: windows, signs, lamps, screens.
    Glow,
    // Weathered variants of the everyday surfaces: the same texture with
    // stains, cracks, rust streaks and worn paint baked in. Cheap and
    // run-down buildings and streets are moved onto these by
    // [`Geometry::weather`], so grit is a material, not extra triangles.
    WornConcrete,
    WornPlaster,
    WornBrick,
    WornPanel,
    WornMetal,
    WornPaving,
    WornAsphalt,
    /// Shipping-container sheet: trapezoidal corrugation at the ISO pitch
    /// (about 0.28 m) on a large tile, so the paint's mottling does not
    /// repeat across one unit. Last in the enum so older indices stay put.
    Container,
    WornContainer,
    /// Paint on the ground: lane lines, stop lines, zebras, lane arrows, parking
    /// bays, courts. Flat, with no edge of its own. [r45-crew] The asphalt's own
    /// grain under a coat of white: lit, shaded and rained on like the road it
    /// lies on, and by night only faintly bright of itself (`daylight.rs`). (It
    /// was unlit, and at night a hundred times as bright as the road.)
    Paint,
    /// Tactile paving at a dropped kerb: a square grid of truncated domes
    /// in the texture, so a pad is two triangles however many dots it has.
    Tactile,
    // [r36-tex] The materials realism wanted (after the old ones, so older
    // indices stay put).
    /// Asphalt shingles (house roofs).
    Shingles,
    /// Clay roof tiles.
    ClayTile,
    /// Painted timber weatherboard (lap siding).
    Siding,
    /// Stucco and rough render on houses.
    Stucco,
    /// Painted timber trim: fascias, bargeboards, porch posts, frames.
    Trim,
    /// Roof felt / bitumen membrane on flat roofs.
    RoofFelt,
    /// Concrete pavers (drives, plazas, yards).
    Pavers,
    /// Mown lawn.
    Lawn,
    /// Garden soil (beds, allotments).
    Soil,
    /// Bark mulch (beds round shrubs and trees).
    Mulch,
    /// Loose gravel.
    Gravel,
    /// Sand (beaches, pits).
    Sand,
    // [r36-trees] The trees' own surfaces (after the others, so older
    // indices stay put).
    /// Leaf-cluster cards: alpha-tested photo leaves from the foliage atlas,
    /// lit through from behind, swaying in the wind (`nd_app`'s foliage
    /// material). Their UVs are atlas UVs, their `aux` the wind's
    /// (`trees::wind_aux`).
    Leaves,
    /// Tree bark: trunks and limbs (UVs in metres round and along the limb;
    /// `aux` the wind's, as the leaves').
    Bark,
    /// [r42-look] Small glazed facade tiles: what most East Asian blocks
    /// wear (a coat's material, `buildings::coat`; appended, as above).
    Tile,
    /// [r43-color] Debris netting on a scaffold: woven mesh the building
    /// shows through, as dense as the vertex alpha says (appended, as above).
    Net,
}

impl Surface {
    pub const ALL: [Surface; 43] = [
        Surface::Concrete,
        Surface::Plaster,
        Surface::Brick,
        Surface::Stone,
        Surface::Panel,
        Surface::Metal,
        Surface::Rust,
        Surface::Glass,
        Surface::Wood,
        Surface::Tarp,
        Surface::Asphalt,
        Surface::Paving,
        Surface::Dirt,
        Surface::Foliage,
        Surface::Matte,
        Surface::Glow,
        Surface::WornConcrete,
        Surface::WornPlaster,
        Surface::WornBrick,
        Surface::WornPanel,
        Surface::WornMetal,
        Surface::WornPaving,
        Surface::WornAsphalt,
        Surface::Container,
        Surface::WornContainer,
        Surface::Paint,
        Surface::Tactile,
        Surface::Shingles,
        Surface::ClayTile,
        Surface::Siding,
        Surface::Stucco,
        Surface::Trim,
        Surface::RoofFelt,
        Surface::Pavers,
        Surface::Lawn,
        Surface::Soil,
        Surface::Mulch,
        Surface::Gravel,
        Surface::Sand,
        Surface::Leaves,
        Surface::Bark,
        Surface::Tile,
        Surface::Net,
    ];

    /// The surfaces that have a weathered variant, paired with it.
    pub const WEATHERED: [(Surface, Surface); 8] = [
        (Surface::Concrete, Surface::WornConcrete),
        (Surface::Plaster, Surface::WornPlaster),
        (Surface::Brick, Surface::WornBrick),
        (Surface::Panel, Surface::WornPanel),
        (Surface::Metal, Surface::WornMetal),
        (Surface::Paving, Surface::WornPaving),
        (Surface::Asphalt, Surface::WornAsphalt),
        (Surface::Container, Surface::WornContainer),
    ];

    /// The clean surface a weathered one is made from (itself otherwise):
    /// tiling, roughness and bump follow the base material.
    pub fn base(self) -> Surface {
        Surface::WEATHERED.iter().find(|(_, w)| *w == self).map(|(b, _)| *b).unwrap_or(self)
    }

    /// The weathered variant of a surface, if it has one.
    pub fn worn(self) -> Option<Surface> {
        Surface::WEATHERED.iter().find(|(b, _)| *b == self).map(|(_, w)| *w)
    }

    pub fn is_worn(self) -> bool {
        self.base() != self
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// [r36-tex] How much the material scales the texture set's roughness
    /// (1: as the photo has it). Glass and metal sheen more than their
    /// photos' roughness says (the photos are of dull, weathered samples).
    pub fn roughness_scale(self) -> f32 {
        // [r45-crew] The photo of cracked asphalt is far glossier than the one
        // of new asphalt (0.46 against 0.77): an old street stood white in the
        // sun and its lines were lost in the glare.
        if self == Surface::WornAsphalt {
            return 1.7;
        }
        match self.base() {
            Surface::Glass => 0.25,
            Surface::Metal | Surface::Container => 0.8,
            Surface::Panel => 0.7,
            // Glazed: it takes a sheen in the sun, seen from far off.
            Surface::Tile => 0.6,
            Surface::Matte => 0.9,
            Surface::Paint => 0.85,
            // [r45-homes] Grass and earth do not shine.
            Surface::Lawn | Surface::Dirt | Surface::Soil | Surface::Mulch => 1.3,
            _ => 1.0,
        }
    }

    pub fn metallic(self) -> f32 {
        if self.is_worn() {
            return self.base().metallic() * 0.7;
        }
        match self {
            Surface::Metal => 0.75,
            // [r8] Painted steel is no mirror: at 0.45 a navy or oxblood
            // box took the sky's colour and read white (Harvey's "mostly
            // white" stacks).
            Surface::Container => 0.06,
            Surface::Panel => 0.5,
            Surface::Rust => 0.35,
            Surface::Glass => 0.3,
            Surface::Matte => 0.2,
            _ => 0.0,
        }
    }

    /// [r36-tex] The surface a flat ground polygon of `self` wears: leaves
    /// laid flat as ground are a mown lawn (every lot's and park's lawn
    /// was drawn as `Foliage`, the leaf texture).
    pub fn laid_flat(self) -> Surface {
        if self == Surface::Foliage { Surface::Lawn } else { self }
    }

    /// Unlit, with no texture.
    pub fn is_glow(self) -> bool {
        self == Surface::Glow
    }

    /// Light, or paint on the ground: no body of its own that throws a shadow or
    /// that something could stand on.
    pub fn is_mark(self) -> bool {
        matches!(self, Surface::Glow | Surface::Paint)
    }
}

/// [r4-style] How close the camera must be for a part of a building to be
/// drawn. The base mesh is always drawn; the two detail layers are spawned
/// as meshes of their own that the renderer drops with distance, so a city
/// of thousands of AC units, frames and pipes only pays for the ones near
/// the camera. Every layer is generated every time, from the same seed: the
/// detail is a permanent part of the building, only hidden when far off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Lod {
    /// Always drawn: the mass, the lit windows and every glowing sign.
    #[default]
    Base,
    /// Reads from a few blocks away: awnings, cages, tanks, shacks, cores'
    /// steel. Drawn to [`Lod::MID_RANGE`].
    Mid,
    /// The grain seen up close: AC units, frames, laundry, pipes, railings,
    /// streaks. Drawn to [`Lod::NEAR_RANGE`].
    Near,
    /// [r20-arch] What only reads from across the street: the window
    /// reveals and sills of the dense rows above the street floors (a tower
    /// of them is hundreds of windows). Drawn to [`Lod::CLOSE_RANGE`] (the
    /// shared `DetailBand::Close`, 140 m).
    Close,
}

impl Lod {
    /// The detail layers, in [`Geometry::detail`] order.
    pub const DETAIL: [Lod; 3] = [Lod::Mid, Lod::Near, Lod::Close];
    /// Camera distance (m, to the middle of the chunk's detail) past which
    /// mid detail is dropped.
    /// ([r13-detail] the shared band, `crate::detail::DetailBand::Mid`.)
    pub const MID_RANGE: f32 = crate::detail::DetailBand::Mid.range();
    /// Camera distance past which near detail is dropped.
    pub const NEAR_RANGE: f32 = crate::detail::DetailBand::Near.range();
    /// Camera distance past which close detail is dropped.
    pub const CLOSE_RANGE: f32 = crate::detail::DetailBand::Close.range();

    /// Index into [`Geometry::detail`], or `None` for the base mesh.
    pub fn layer(self) -> Option<usize> {
        match self {
            Lod::Base => None,
            Lod::Mid => Some(0),
            Lod::Near => Some(1),
            Lod::Close => Some(2),
        }
    }
}

/// [r13-detail] A line washing may hang from, left by a building style for
/// the household layer: from `a` to `b` (world, metres), sagging `sag` at
/// the middle. `window`: a pole out of a window (a flat's), else a line in
/// a yard, an alley or across a roof.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WashLine {
    pub a: glam::Vec3,
    pub b: glam::Vec3,
    pub sag: f32,
    pub window: bool,
}

impl WashLine {
    /// The point `t` (0..1) along the line, with its sag.
    pub fn at(&self, t: f32) -> glam::Vec3 {
        self.a.lerp(self.b, t) - glam::Vec3::Y * (self.sag * 4.0 * t * (1.0 - t))
    }

    pub fn len(&self) -> f32 {
        self.a.distance(self.b)
    }
}

/// [r18-detail] A vehicle parked on a lot or a deck, left out of the mesh
/// for the renderer to stand there as a vehicle of its own (far and near
/// model): world position (x, height, z), heading (`draw_parked`'s `yaw`)
/// and look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParkedCar {
    pub at: glam::Vec3,
    pub yaw: f32,
    pub model: nd_sim::VehicleModel,
}

/// [r45-polish] A bicycle left out of the mesh like a [`ParkedCar`]: where it
/// stands, which way on the map it points, its frame's color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeftBike {
    pub at: glam::Vec3,
    pub yaw: f32,
    pub frame: [f32; 3],
}

impl LeftBike {
    /// The same bike in a drawing turned by `yaw` and moved to `at`
    /// ([`Geometry::append_transformed`]).
    fn moved(&self, at: glam::Vec3, yaw: f32) -> Self {
        let p = glam::Vec2::from_angle(yaw).rotate(glam::Vec2::new(self.at.x, self.at.z));
        Self { at: at + glam::Vec3::new(p.x, self.at.y, p.y), yaw: self.yaw + yaw, ..*self }
    }
}

/// [r25-viewdeck] An observatory dome whose shutter, slit and telescope
/// are left out of the mesh for the renderer to open and turn
/// (`Ctx::animated_rotors`): the centre of its springing (world x/z, the
/// building's own ground at 0), its radius and whether it is the great
/// dome (copper) or a lesser one (silver).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DomeRig {
    pub at: glam::Vec3,
    pub radius: f32,
    pub main: bool,
}

/// [r25-viewdeck] A coin-op city viewer on a deck: where someone using it
/// stands (world x/z, behind its eyepieces) and the way it looks out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewerSpot {
    pub at: glam::Vec2,
    pub out: glam::Vec2,
}

/// [r46-boats] The radius (m) of the ball of light a lamp ([`Geometry::lamps`])
/// is near the camera. It shines on whatever reaches into it from either side:
/// a lantern less than this under a thin roof lit the top of it.
pub const LAMP_RADIUS: f32 = 0.25;

/// Mesh data split by surface. Empty surfaces are skipped by the renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub parts: Vec<MeshData>,
    /// Landing pads drawn (helipads, rooftop decks, vertiport pads): the
    /// centre of each deck's top, world coordinates. The renderer lands
    /// aircraft on them.
    pub pads: Vec<glam::Vec3>,
    /// Tower crane heads left out of the mesh for the renderer to slew
    /// (`Ctx::animated_cranes`), in world position.
    pub cranes: Vec<crate::buildings::CraneRig>,
    /// [look] Lamp heads drawn (`lamp_post_world`): the centre under the
    /// lantern, world coordinates. The renderer hangs real lights on the
    /// ones near the camera at night.
    pub lamps: Vec<glam::Vec3>,
    /// [games] A stadium's game-day dressing (crowds, players, the cars of
    /// the away fans), left out of the mesh for the renderer to show on a
    /// game day.
    pub games: Vec<crate::buildings::GameRig>,
    /// [K34] Where a depot stacks its real boxes (`Ctx::real_boxes`): the
    /// renderer stands the boxes stored there in these, in order.
    pub box_slots: Vec<crate::buildings::BoxSlot>,
    /// [r13-detail] Where washing may hang (a style's lines and poles, world
    /// coordinates, the building's own ground at 0): the style draws the
    /// line or the pole, the household layer (`crate::yards`) hangs the
    /// washing on it when a household there has some out (by the weather).
    pub washing: Vec<WashLine>,
    /// [r4-style] The detail layers ([`Lod::DETAIL`] order), each split by
    /// surface like `parts`; empty until a generator draws into one (with
    /// [`Geometry::lod`]). Never holds glow: lit windows and signs stay in
    /// the base mesh so the night city reads the same from afar.
    pub detail: [Vec<MeshData>; 3],
    /// [r18-detail] Parked vehicles left out of the mesh (only while
    /// [`Geometry::live_parked`]; otherwise they are drawn in).
    pub parked: Vec<ParkedCar>,
    /// [r45-polish] And the bicycles (`props::bicycle`).
    pub bikes: Vec<LeftBike>,
    /// [r18-detail] Whether `vehicles::draw_parked` leaves its vehicle in
    /// [`Geometry::parked`] instead of drawing it into the mesh.
    pub live_parked: bool,
    /// [r46-trees] The plants of a drawing shown live
    /// ([`Geometry::live_trees`]): instances of the tree models
    /// (`tree_models`), which the renderer draws near and as pictures far
    /// off. In any other drawing their meshes are among the parts.
    pub trees: Vec<crate::tree_models::Instance>,
    pub live_trees: bool,
    /// [r21-detail] Gutters drawn along eaves (world coordinates): the
    /// finishing pass (`buildings::footing::dress`) runs a downpipe from
    /// their ends down the wall it finds under them, and empties this.
    pub gutters: Vec<Gutter>,
    /// [r25-viewdeck] Observatory domes the renderer opens and turns.
    pub domes: Vec<DomeRig>,
    /// [r25-viewdeck] Coin-op viewers drawn: where their users stand.
    pub viewers: Vec<ViewerSpot>,
    /// [r45-people] People about it whom the sim does not know by name
    /// (swimmers, the dealers of a park let go): the renderer draws them as
    /// it draws everyone.
    pub people: Vec<crate::people::StandIn>,
    /// [r45-people] Where a building site's crew may stand, up on the deck
    /// being worked and in the yard by turns. The renderer stands the site's
    /// own people there.
    pub footholds: Vec<glam::Vec3>,
    /// Where [`Geometry::part`] sends what is drawn now.
    lod: Lod,
}

/// [r21-detail] A gutter as drawn: its bottom edge's outer line from `a` to
/// `b` (world, the building's own ground at 0), facing `out` (world x/z)
/// away from the wall under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gutter {
    pub a: glam::Vec3,
    pub b: glam::Vec3,
    pub out: glam::Vec2,
}

impl Default for Geometry {
    fn default() -> Self {
        Self { parts: (0..Surface::ALL.len()).map(|_| MeshData::default()).collect(), pads: Vec::new(), cranes: Vec::new(), lamps: Vec::new(), games: Vec::new(), box_slots: Vec::new(), washing: Vec::new(), detail: [Vec::new(), Vec::new(), Vec::new()], parked: Vec::new(), bikes: Vec::new(), live_parked: false, trees: Vec::new(), live_trees: false, gutters: Vec::new(), domes: Vec::new(), viewers: Vec::new(), people: Vec::new(), footholds: Vec::new(), lod: Lod::Base }
    }
}

impl Geometry {
    /// [r46-trees] An empty one, its plants to be kept as instances or drawn
    /// into its meshes ([`Geometry::live_trees`]).
    pub fn with_live_trees(live_trees: bool) -> Geometry {
        Geometry { live_trees, ..Default::default() }
    }

    /// [r46-trees] An empty one for a part of this drawing: its parked cars and
    /// plants are kept the same way.
    pub fn like(&self) -> Geometry {
        Geometry { live_parked: self.live_parked, live_trees: self.live_trees, ..Default::default() }
    }

    /// [r46-trees] Its plants kept as instances, as rough bodies (a post and a
    /// drum each): for whatever is put where nothing stands yet.
    pub fn plants(&self) -> MeshData {
        let mut m = MeshData::default();
        self.trees.iter().for_each(|t| t.rough(&mut m));
        m
    }

    /// The mesh for surface `s` in the layer being drawn ([`Geometry::lod`]):
    /// every primitive a generator emits comes through here. Glow and paint
    /// always go to the base mesh.
    pub fn part(&mut self, s: Surface) -> &mut MeshData {
        match self.lod.layer().filter(|_| !s.is_mark()) {
            None => &mut self.parts[s.index()],
            Some(k) => {
                let layer = &mut self.detail[k];
                if layer.is_empty() {
                    layer.resize_with(Surface::ALL.len(), MeshData::default);
                }
                &mut layer[s.index()]
            }
        }
    }

    /// Draw `body` into detail layer `lod` (back to the layer before after).
    pub fn lod<R>(&mut self, lod: Lod, body: impl FnOnce(&mut Geometry) -> R) -> R {
        let was = std::mem::replace(&mut self.lod, lod);
        let r = body(self);
        self.lod = was;
        r
    }

    /// One detail layer by surface (empty surfaces skipped).
    pub fn detail_iter(&self, lod: Lod) -> impl Iterator<Item = (Surface, &MeshData)> {
        let layer = lod.layer().map_or(&[][..], |k| &self.detail[k][..]);
        Surface::ALL.iter().copied().zip(layer.iter()).filter(|(_, m)| !m.is_empty())
    }

    /// Whether any detail was drawn.
    pub fn has_detail(&self) -> bool {
        self.detail.iter().any(|l| l.iter().any(|m| !m.is_empty()))
    }

    /// [r36-trees] (fix 2) Where every detail layer's meshes stand now
    /// (vertices, indices).
    pub fn detail_marks(&self) -> [Vec<(usize, usize)>; 3] {
        self.detail.each_ref().map(|l| l.iter().map(|m| (m.positions.len(), m.indices.len())).collect())
    }

    /// Fold the detail layers into the base mesh (a building coming down is
    /// cut as one).
    pub fn flatten_detail(&mut self) {
        for layer in self.detail.iter_mut() {
            for (a, b) in self.parts.iter_mut().zip(std::mem::take(layer).iter()) {
                a.append(b);
            }
        }
    }

    /// Every mesh, base and detail, for passes that move or recolour all of
    /// them (raising onto a pad, snow).
    pub fn meshes_mut(&mut self) -> impl Iterator<Item = (Surface, &mut MeshData)> {
        let base = Surface::ALL.iter().copied().zip(self.parts.iter_mut());
        let [mid, near, close] = &mut self.detail;
        base.chain(Surface::ALL.iter().copied().zip(mid.iter_mut())).chain(Surface::ALL.iter().copied().zip(near.iter_mut())).chain(Surface::ALL.iter().copied().zip(close.iter_mut()))
    }

    pub fn get(&self, s: Surface) -> &MeshData {
        &self.parts[s.index()]
    }

    pub fn iter(&self) -> impl Iterator<Item = (Surface, &MeshData)> {
        Surface::ALL.iter().copied().zip(self.parts.iter()).filter(|(_, m)| !m.is_empty())
    }

    /// [r44-ground] A number for all the meshes held, detail layers and lamps
    /// too ([`MeshData::fingerprint`]).
    pub fn fingerprint(&self) -> u64 {
        let meshes = self.parts.iter().chain(self.detail.iter().flatten());
        let h = meshes.enumerate().filter(|(_, m)| !m.is_empty()).fold(self.lamps.len() as u64, |h, (k, m)| crate::hash::hash2_salted(h, m.fingerprint(), k as u64));
        let h = self.lamps.iter().flat_map(|l| l.to_array()).fold(h, |h, v| crate::hash::hash2(h, v.to_bits() as u64));
        self.trees.iter().fold(h, |h, t| t.hashed(h))
    }

    pub fn append(&mut self, other: &Geometry) {
        for (a, b) in self.parts.iter_mut().zip(other.parts.iter()) {
            a.append(b);
        }
        for (mine, theirs) in self.detail.iter_mut().zip(other.detail.iter()) {
            if theirs.is_empty() {
                continue;
            }
            if mine.is_empty() {
                mine.resize_with(Surface::ALL.len(), MeshData::default);
            }
            for (a, b) in mine.iter_mut().zip(theirs.iter()) {
                a.append(b);
            }
        }
        self.pads.extend_from_slice(&other.pads);
        self.cranes.extend(other.cranes.iter().cloned());
        self.lamps.extend_from_slice(&other.lamps);
        self.games.extend(other.games.iter().cloned());
        self.box_slots.extend_from_slice(&other.box_slots);
        self.washing.extend_from_slice(&other.washing);
        self.parked.extend_from_slice(&other.parked);
        self.bikes.extend_from_slice(&other.bikes);
        self.trees.extend_from_slice(&other.trees);
        self.gutters.extend_from_slice(&other.gutters);
        self.domes.extend_from_slice(&other.domes);
        self.viewers.extend_from_slice(&other.viewers);
        self.people.extend_from_slice(&other.people);
        self.footholds.extend_from_slice(&other.footholds);
    }

    /// [r25-art] The meshes of `other` (base and detail), turned by `yaw`
    /// about the vertical (its +x along `(cos yaw, sin yaw)` in world x, z)
    /// and moved to `at`: a part drawn once in its own coordinates and
    /// stood somewhere (`MeshData::append_transformed` per surface).
    /// [r46-trees] Its plants too.
    pub fn append_transformed(&mut self, other: &Geometry, at: glam::Vec3, yaw: f32) {
        self.trees.extend(other.trees.iter().map(|t| t.moved(at, yaw)));
        self.bikes.extend(other.bikes.iter().map(|b| b.moved(at, yaw)));
        for (a, b) in self.parts.iter_mut().zip(other.parts.iter()) {
            if !b.is_empty() {
                a.append_transformed(b, at, yaw);
            }
        }
        for (mine, theirs) in self.detail.iter_mut().zip(other.detail.iter()) {
            if theirs.iter().all(|m| m.is_empty()) {
                continue;
            }
            if mine.is_empty() {
                mine.resize_with(Surface::ALL.len(), MeshData::default);
            }
            for (a, b) in mine.iter_mut().zip(theirs.iter()) {
                if !b.is_empty() {
                    a.append_transformed(b, at, yaw);
                }
            }
        }
    }

    /// Move every surface that has a weathered variant onto it: the whole
    /// building or street reads as run down without a single extra triangle.
    pub fn weather(&mut self) {
        for layer in std::iter::once(&mut self.parts).chain(self.detail.iter_mut().filter(|l| !l.is_empty())) {
            for (base, worn) in Surface::WEATHERED {
                let m = std::mem::take(&mut layer[base.index()]);
                layer[worn.index()].append(&m);
            }
        }
    }

    /// Triangles in the base mesh and every detail layer.
    pub fn triangle_count(&self) -> usize {
        self.base_triangle_count() + self.detail.iter().flatten().map(|m| m.indices.len() / 3).sum::<usize>()
    }

    /// Triangles in the base mesh only (what is drawn from far off).
    pub fn base_triangle_count(&self) -> usize {
        self.parts.iter().map(|m| m.indices.len() / 3).sum()
    }

    /// Triangles in one detail layer.
    pub fn detail_triangle_count(&self, lod: Lod) -> usize {
        lod.layer().map_or(0, |k| self.detail[k].iter().map(|m| m.indices.len() / 3).sum())
    }
}
