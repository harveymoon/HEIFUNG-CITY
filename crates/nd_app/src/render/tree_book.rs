//! [r46-trees] The picture book: every plant model the city wears
//! (`nd_procgen::tree_models`), drawn once, as the meshes of the trees near
//! the camera ([`NearModel`]) and as the pictures of the far ones
//! (`nd_procgen::tree_pictures`), on the graphics card.
//!
//! A model that stands somewhere has a place in the book
//! ([`TreeBook::place`]): a row of the table the cards' shader reads
//! (`far_trees`), and a field on one of the pages, which are the layers of
//! three texture arrays (color; normal; leaf share and depth). It is drawn
//! and its pictures are taken on the city's worker threads, packed there, and
//! carried to the graphics card a few megabytes a frame: nothing here takes a
//! frame long, and the loading card waits for all of it (`first_build::Out`).
//! Until its meshes are in, a plant's near parts wait for them (`plants`);
//! until its pictures are, its row says so and its cards are not drawn.

use super::first_build::{pool, Out};
use super::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    CommandEncoderDescriptor, Extent3d, Origin3d, ShaderType, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::texture::GpuImage;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use bevy::tasks::{block_on, Task};
use nd_procgen::leaf_outline::CORNERS;
use nd_procgen::palette::Palette;
use nd_procgen::tree_models::{draw_model, ModelKey};
use nd_procgen::tree_pictures::{LeafAtlas, Model, Pictures, BORDER, GRID, LEVELS, UNIT};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};

/// Rows of the table: the models a city can wear at once, and one that is
/// never there (the last).
pub(super) const ROWS: usize = 256;

/// A page's side in texels, and one of its cells': the smallest piece a
/// plant's pictures are laid out by, [`GRID`] times a picture's [`UNIT`].
pub(super) const PAGE: u32 = 1536;
const CELL: u32 = (GRID * UNIT) as u32;
/// Cells along a page's side (a page's free cells are the bits of a `u64`).
const ACROSS: u32 = PAGE / CELL;

/// The book grows by this many pages, up to [`MOST`] (4.7 MB each).
const GROW: u32 = 4;
const MOST: u32 = 32;

/// The maps: the colors, and half as large the normals and the leaf shares
/// with the depths.
pub(super) const MAPS: usize = 3;
type Maps = [Handle<Image>; MAPS];

/// How much goes to the graphics card in a frame.
const CARRY: usize = 6 << 20;

/// What the cards' shader knows of a plant model.
#[derive(ShaderType, Clone, Copy, Debug, PartialEq, Reflect)]
pub(super) struct Row {
    /// Its room (`tree_pictures::Body`): xyz the middle, w the radius.
    pub body: Vec4,
    /// x: half its height; y: its page (under 0: its pictures are not in
    /// yet); z: a picture's texels for a meter of the model.
    pub page: Vec3,
    /// xyz: the color its leaves are drawn in (`Model::leaf_color`: a white,
    /// which a plant's tint falls on); w: 1 if they turn in autumn.
    pub leaf: Vec4,
    /// Its first picture on the page: xy its corner, zw its size (0..1).
    pub place: Vec4,
    /// The card's corners across and up a picture (0..1), two to a vector.
    pub rim: [Vec4; CORNERS / 2],
}

impl Default for Row {
    fn default() -> Self {
        Self { body: Vec4::ZERO, page: Vec3::new(0.0, -1.0, 1.0), leaf: Vec4::ZERO, place: Vec4::ZERO, rim: [Vec4::ZERO; CORNERS / 2] }
    }
}

#[derive(ShaderType, Clone, Debug, PartialEq, Reflect)]
pub(super) struct Table {
    pub rows: [Row; ROWS],
}

impl Default for Table {
    fn default() -> Self {
        Self { rows: [Row::default(); ROWS] }
    }
}

/// The book. (Its pages are the cards' material's: `far_trees`.)
#[derive(Resource, Default)]
pub(super) struct TreeBook {
    /// How often it was opened for another palette ([`TreeBook::open`]; 0:
    /// never yet), that palette, and a number that stands for it.
    pub opened: u32,
    palette: Arc<Palette>,
    stamp: u64,
    models: HashMap<ModelKey, Entry>,
    pub table: Table,
    /// Goes up when the table or the pages change.
    pub edition: u32,
    /// Each page's taken cells.
    pages: Vec<u64>,
    /// The maps (None: no page yet), and the layers they have.
    pub maps: Option<Maps>,
    layers: u32,
    /// Models being drawn or having their pictures taken, pictures taken, and
    /// on their way to the graphics card.
    making: Vec<(ModelKey, Out, Making)>,
    taken: VecDeque<(u32, Out, Taken)>,
    moves: Vec<Move>,
}

/// A model in the book: its row, and its meshes once they are made.
struct Entry {
    row: u32,
    near: Option<NearModel>,
}

/// A model whole, for the plants near the camera: the larger leaf cards with
/// the crowns' middles, the smaller cards, the bark, and whatever else is
/// solid (a cactus's body), each with its triangles.
#[derive(Default)]
pub(super) struct NearModel {
    pub leaves: Option<(Handle<Mesh>, u32)>,
    pub small: Option<(Handle<Mesh>, u32)>,
    pub bark: Option<(Handle<Mesh>, u32)>,
    pub body: Option<(Handle<Mesh>, u32)>,
}

/// What a worker thread is at for a model: its meshes first (they are quick,
/// and wanted by the plants the camera stands among), then its pictures, of
/// the same drawing.
enum Making {
    Meshes(Task<(Geometry, [Option<(Mesh, u32)>; 4])>),
    Pictures(Task<Taken>),
}

/// A model's pictures, packed.
struct Taken {
    row: Row,
    /// Cells across and up a page.
    cells: [u32; 2],
    /// Every level of every map.
    maps: [Vec<Vec<u8>>; MAPS],
}

impl Taken {
    fn bytes(&self) -> usize {
        self.maps.iter().flatten().map(Vec::len).sum()
    }
}

/// Work for the graphics card, in order.
enum Move {
    /// Larger maps: what the old ones held, copied over.
    Grow { from: Maps, to: Maps, layers: u32 },
    /// A plant's pictures onto a page.
    Bind { to: Maps, page: u32, at: [u32; 2], cells: [u32; 2], maps: [Vec<Vec<u8>>; MAPS], _out: Out },
}

/// The foliage atlas, decoded, for as long as pictures are being taken.
fn atlas() -> Arc<LeafAtlas> {
    static ATLAS: Mutex<Weak<LeafAtlas>> = Mutex::new(Weak::new());
    let mut held = ATLAS.lock().unwrap_or_else(|e| e.into_inner());
    held.upgrade().unwrap_or_else(|| {
        let set = nd_textures::get("foliage").expect("the foliage set");
        let (c, n) = (nd_textures::parse(set.albedo).expect("the atlas's color"), nd_textures::parse(set.normal).expect("the atlas's normals"));
        let made = Arc::new(LeafAtlas::new(c.width as usize, c.height as usize, &nd_textures::decode_rgba8(&c), &nd_textures::decode_rgba8(&n)));
        *held = Arc::downgrade(&made);
        made
    })
}

/// A model's drawing and its meshes, in [`NearModel`]'s order.
fn draw(palette: &Palette, key: ModelKey) -> (Geometry, [Option<(Mesh, u32)>; 4]) {
    let g = draw_model(palette, key);
    let (mut leaves, mut small) = (g.get(Surface::Leaves).clone(), MeshData::default());
    let (mut bark, mut body) = (g.get(Surface::Bark).clone(), g.get(Surface::Foliage).clone());
    for lod in nd_procgen::Lod::DETAIL {
        for (s, m) in g.detail_iter(lod) {
            match s {
                // (The crown's outer cards cast its shadow with the inner.)
                Surface::Leaves if lod == nd_procgen::Lod::Mid => leaves.append(m),
                Surface::Leaves => small.append(m),
                Surface::Bark => bark.append(m),
                Surface::Foliage => body.append(m),
                _ => {}
            }
        }
    }
    let made = [leaves, small, bark, body].map(|m| (!m.is_empty()).then(|| (to_mesh(&m, true), (m.indices.len() / 3) as u32)));
    (g, made)
}

fn take(geo: &Geometry, key: ModelKey, bc: bool) -> Taken {
    let model = Model::of(geo);
    let p = Pictures::take(&model, &atlas());
    let [w, h] = p.size;
    let colors = |(l, rgba): (usize, &Vec<u8>)| if bc { nd_textures::encode_bc3(rgba, (w * GRID) >> l, (h * GRID) >> l) } else { rgba.clone() };
    let two = |c: [usize; 2]| {
        let level = move |(l, rgba): (usize, &Vec<u8>)| if bc { nd_textures::encode_bc5(rgba, (w * GRID) >> (l + 1), (h * GRID) >> (l + 1), c) } else { rgba.chunks_exact(4).flat_map(|t| [t[c[0]], t[c[1]]]).collect() };
        p.shape.iter().enumerate().map(level).collect()
    };
    let b = p.body;
    let high = (b.radius + b.half) * std::f32::consts::SQRT_2;
    let fine = ((w * h) as f32 / (2.0 * b.radius * high * BORDER * BORDER)).sqrt();
    let rim = std::array::from_fn(|i| Vec4::new(p.rim[2 * i][0], p.rim[2 * i][1], p.rim[2 * i + 1][0], p.rim[2 * i + 1][1]));
    let turns = !nd_procgen::trees::LeafCell::of(key.species).evergreen();
    Taken {
        row: Row {
            body: b.center.extend(b.radius),
            page: Vec3::new(b.half, -1.0, fine),
            leaf: model.leaf_color().extend(turns as u8 as f32),
            place: Vec4::new(0.0, 0.0, w as f32, h as f32) / PAGE as f32,
            rim,
        },
        cells: [(w / UNIT) as u32, (h / UNIT) as u32],
        maps: [p.color.iter().enumerate().map(colors).collect(), two([0, 1]), two([2, 3])],
    }
}

/// The room for `cells` on the first page that has it (a new page if need
/// be): its page and its corner, in cells.
fn field(pages: &mut Vec<u64>, [w, h]: [u32; 2]) -> Option<[u32; 3]> {
    let line = (1u64 << w) - 1;
    for p in 0..MOST {
        if pages.len() == p as usize {
            pages.push(0);
        }
        for (y, x) in (0..=ACROSS - h).flat_map(|y| (0..=ACROSS - w).map(move |x| (y, x))) {
            let room = (0..h).fold(0u64, |m, k| m | line << ((y + k) * ACROSS + x));
            if pages[p as usize] & room == 0 {
                pages[p as usize] |= room;
                return Some([p, x, y]);
            }
        }
    }
    None
}

/// How often a map is halved before its first level, and the bytes of a
/// texel that is not packed.
fn halvings(map: usize) -> u32 {
    (map > 0) as u32
}
fn texel_bytes(map: usize) -> u32 {
    if map == 0 { 4 } else { 2 }
}

/// An empty map.
fn map(which: usize, layers: u32, bc: bool) -> Image {
    let side = PAGE >> halvings(which);
    let format = match (which, bc) {
        (0, true) => TextureFormat::Bc3RgbaUnormSrgb,
        (0, false) => TextureFormat::Rgba8UnormSrgb,
        (_, true) => TextureFormat::Bc5RgUnorm,
        (_, false) => TextureFormat::Rg8Unorm,
    };
    let mut img = Image::new_uninit(Extent3d { width: side, height: side, depth_or_array_layers: layers }, TextureDimension::D2, format, bevy::asset::RenderAssetUsages::RENDER_WORLD);
    img.texture_descriptor.mip_level_count = LEVELS as u32 - halvings(which);
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    img.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor::linear());
    img
}

impl TreeBook {
    /// Turn to a palette: the models of one with other leaves, bark or snow
    /// are thrown away, places and all, and every plant is planted anew by
    /// whoever draws it.
    pub(super) fn open(&mut self, palette: &Palette) {
        let mut h = DefaultHasher::new();
        format!("{:?}{:?}{:?}{:?}", palette.foliage, palette.foliage_dry, palette.bark, palette.snow).hash(&mut h);
        let stamp = h.finish();
        if self.opened == 0 || self.stamp != stamp {
            *self = Self { opened: self.opened + 1, palette: Arc::new(palette.clone()), stamp, maps: self.maps.take(), layers: self.layers, edition: self.edition + 1, ..default() };
        }
    }

    /// Give a model its place, and a job to draw it, if it is new.
    pub(super) fn place(&mut self, key: ModelKey) {
        if self.models.contains_key(&key) {
            return;
        }
        let row = self.models.len().min(ROWS - 1) as u32;
        self.models.insert(key, Entry { row, near: None });
        let palette = self.palette.clone();
        self.making.push((key, Out::new(), Making::Meshes(pool().spawn(async move { draw(&palette, key) }))));
    }

    /// The row of a model's place (one that has none: the last, which is
    /// never in).
    pub(super) fn row(&self, key: ModelKey) -> u32 {
        self.models.get(&key).map_or(ROWS as u32 - 1, |m| m.row)
    }

    /// A model's own meshes, once they are made.
    pub(super) fn near(&self, key: ModelKey) -> Option<&NearModel> {
        self.models.get(&key)?.near.as_ref()
    }

    /// Every model whose meshes are made.
    pub(super) fn made(&self) -> impl Iterator<Item = &NearModel> {
        self.models.values().filter_map(|m| m.near.as_ref())
    }

    /// A model that is made: a leaf mesh and a bark mesh, both empty.
    #[cfg(test)]
    pub(super) fn make_up(&mut self, key: ModelKey) {
        let mesh = || Some((Handle::default(), 1));
        self.models.insert(key, Entry { row: 0, near: Some(NearModel { leaves: mesh(), bark: mesh(), ..default() }) });
    }

    /// Take over what the workers finished: meshes at once, pictures into the
    /// line for the graphics card.
    fn gather(&mut self, meshes: &mut Assets<Mesh>, bc: bool) {
        let mut i = 0;
        while i < self.making.len() {
            let done = match &self.making[i].2 {
                Making::Meshes(t) => t.is_finished(),
                Making::Pictures(t) => t.is_finished(),
            };
            if !done {
                i += 1;
                continue;
            }
            let (key, out, work) = self.making.swap_remove(i);
            let Some(entry) = self.models.get_mut(&key) else { continue };
            match work {
                Making::Meshes(t) => {
                    let (geo, made) = block_on(t);
                    let [leaves, small, bark, body] = made.map(|m| m.map(|(mesh, n)| (meshes.add(mesh), n)));
                    entry.near = Some(NearModel { leaves, small, bark, body });
                    // (The last row has no pictures: `row`.)
                    if entry.row as usize == ROWS - 1 {
                        warn_once!("the picture book has no row left: some plants are not drawn far off");
                    } else {
                        self.making.push((key, out, Making::Pictures(pool().spawn(async move { take(&geo, key, bc) }))));
                    }
                }
                Making::Pictures(t) => self.taken.push_back((entry.row, out, block_on(t))),
            }
        }
    }

    /// (Models with a place, pages in use, megabytes of maps.)
    fn stats(&self, bc: bool) -> (usize, usize, f32) {
        let bytes = |m: usize| (halvings(m)..LEVELS as u32).map(|l| (PAGE >> l).pow(2) * if bc { 1 } else { texel_bytes(m) }).sum::<u32>();
        (self.models.len(), self.pages.len(), ((0..MAPS).map(bytes).sum::<u32>() * self.layers) as f32 / 1e6)
    }

    /// Put a model's pictures on a page.
    fn bind(&mut self, row: u32, out: Out, t: Taken, images: &mut Assets<Image>, bc: bool) {
        let Some([page, x, y]) = field(&mut self.pages, t.cells) else {
            warn_once!("the picture book is full: some plants are not drawn far off");
            return;
        };
        if self.pages.len() as u32 > self.layers {
            let layers = (self.pages.len() as u32).next_multiple_of(GROW).min(MOST);
            let to: Maps = std::array::from_fn(|k| images.add(map(k, layers, bc)));
            if let Some(from) = self.maps.replace(to.clone()) {
                self.moves.push(Move::Grow { from, to, layers: self.layers });
            }
            self.layers = layers;
        }
        let Some(to) = self.maps.clone() else { return };
        let r = &mut self.table.rows[row as usize];
        *r = t.row;
        r.page.y = page as f32;
        r.place.x = (x * CELL) as f32 / PAGE as f32;
        r.place.y = (y * CELL) as f32 / PAGE as f32;
        self.edition += 1;
        self.moves.push(Move::Bind { to, page, at: [x, y], cells: t.cells, maps: t.maps, _out: out });
    }
}

/// Whether the graphics card reads BC3.
#[derive(Resource)]
pub(super) struct Packed(pub bool);

pub(super) fn setup(mut commands: Commands, device: Option<Res<RenderDevice>>) {
    commands.insert_resource(Packed(super::materials::bc_supported(device.as_deref())));
}

/// Take in the models and pictures that are ready, a frame's worth of the
/// pictures at a time.
pub(super) fn sync_book(mut book: ResMut<TreeBook>, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut stats: ResMut<super::RenderStats>, bc: Res<Packed>) {
    if book.making.is_empty() && book.taken.is_empty() {
        return;
    }
    let _t = crate::frame_stats::span("tree_book");
    let b = &mut *book;
    b.gather(&mut meshes, bc.0);
    let mut bytes = 0;
    while bytes < CARRY {
        let Some((row, out, t)) = b.taken.pop_front() else { break };
        bytes += t.bytes();
        b.bind(row, out, t, &mut images, bc.0);
    }
    stats.tree_book = b.stats(bc.0);
}

/// What is still to be moved on the graphics card.
#[derive(Resource, Default)]
struct Moves(Vec<Move>);

fn hand_moves(mut main: ResMut<MainWorld>, mut moves: ResMut<Moves>) {
    if let Some(mut b) = main.get_resource_mut::<TreeBook>() {
        if !b.moves.is_empty() {
            moves.0.append(&mut b.moves);
        }
    }
}

/// Do the moves, in order; one whose maps are not made yet waits, and all
/// after it.
fn do_moves(mut moves: ResMut<Moves>, images: Res<RenderAssets<GpuImage>>, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    let mut done = 0;
    for m in &moves.0 {
        let maps = |h: &Maps| h.iter().map(|h| images.get(h)).collect::<Option<Vec<_>>>();
        match m {
            Move::Grow { from, to, layers } => {
                let (Some(from), Some(to)) = (maps(from), maps(to)) else { break };
                let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("tree_book_grow") });
                for k in 0..MAPS {
                    for l in 0..LEVELS as u32 - halvings(k) {
                        let side = PAGE >> (halvings(k) + l);
                        let whole = |g: &'_ GpuImage| -> bevy::render::render_resource::Texture { g.texture.clone() };
                        let (a, b) = (whole(from[k]), whole(to[k]));
                        let info = |t| TexelCopyTextureInfo { texture: t, mip_level: l, origin: Origin3d::ZERO, aspect: TextureAspect::All };
                        enc.copy_texture_to_texture(info(&*a), info(&*b), Extent3d { width: side, height: side, depth_or_array_layers: *layers });
                    }
                }
                queue.submit([enc.finish()]);
            }
            Move::Bind { to, page, at, cells, maps: levels, .. } => {
                let Some(to) = maps(to) else { break };
                for k in 0..MAPS {
                    let bc = to[k].texture_descriptor.format.is_compressed();
                    for (l, data) in levels[k].iter().enumerate() {
                        let px = |c: u32| (c * CELL) >> (l as u32 + halvings(k));
                        let (w, h) = (px(cells[0]), px(cells[1]));
                        queue.write_texture(
                            TexelCopyTextureInfo { texture: &*to[k].texture, mip_level: l as u32, origin: Origin3d { x: px(at[0]), y: px(at[1]), z: *page }, aspect: TextureAspect::All },
                            data,
                            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(if bc { w.div_ceil(4) * 16 } else { w * texel_bytes(k) }), rows_per_image: None },
                            Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                        );
                    }
                }
            }
        }
        done += 1;
    }
    moves.0.drain(..done);
}

/// The graphics card's side of it.
pub(super) fn plugin(app: &mut App) {
    app.init_resource::<TreeBook>();
    if let Some(r) = app.get_sub_app_mut(RenderApp) {
        r.init_resource::<Moves>().add_systems(ExtractSchedule, hand_moves).add_systems(Render, do_moves.in_set(RenderSystems::PrepareResources));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every plant gets room of its own on the pages, inside them, and the
    /// pages fill well.
    #[test]
    fn plants_share_the_pages_without_overlap() {
        let mut pages = Vec::new();
        let sizes = [[4, 7], [5, 7], [3, 6], [3, 6], [4, 7], [2, 2], [2, 5], [6, 7], [4, 7], [2, 3], [3, 7], [8, 7], [2, 2], [4, 6]];
        let mut seen: Vec<([u32; 3], [u32; 2])> = Vec::new();
        for s in sizes.iter().cycle().take(60) {
            let f = field(&mut pages, *s).expect("room");
            assert!(f[1] + s[0] <= ACROSS && f[2] + s[1] <= ACROSS, "{f:?} {s:?}");
            for (g, t) in &seen {
                let apart = f[0] != g[0] || f[1] + s[0] <= g[1] || g[1] + t[0] <= f[1] || f[2] + s[1] <= g[2] || g[2] + t[1] <= f[2];
                assert!(apart, "{f:?} {s:?} over {g:?} {t:?}");
            }
            seen.push((f, *s));
        }
        let cells: u32 = seen.iter().map(|(_, s)| s[0] * s[1]).sum();
        assert!(cells as f32 > 0.75 * (pages.len() as u32 * ACROSS * ACROSS) as f32, "{cells} cells on {} pages", pages.len());
    }

    /// The pages, and the table, hold every model a city can wear at once: all
    /// shapes and builds of all its climate's species, and of those planted in
    /// any climate.
    #[test]
    fn the_book_holds_any_climates_plants() {
        use nd_procgen::terrain::forest::{species, Cover, Site};
        use nd_procgen::tree_models::classes;
        use nd_procgen::tree_pictures::Body;
        use nd_procgen::trees::{pick, Role, Species};
        use nd_procgen::climate::Flora;
        let pal = Palette::default();
        let mut most = 0;
        for flora in [Flora::Dry, Flora::Leafy, Flora::Palms, Flora::Conifers, Flora::Moss] {
            let mut wears: HashSet<Species> = [Species::Broadleaf, Species::Conifer, Species::Palm, Species::Dead, Species::Ball, Species::Bush, Species::Clipped, Species::Hedge].into();
            let lands = [(5.0, 5.0), (5.0, 50.0), (5.0, 500.0), (90.0, 500.0)].map(|(height, water)| Site { height, water, slope: 0.1, relief: 0.0 });
            for r in (0..500).map(|k| k as f32 / 500.0) {
                wears.extend([Role::Street, Role::Garden, Role::Park].map(|role| pick(flora, role, r)));
                for cover in [Cover::Open, Cover::Scrub, Cover::Scattered, Cover::Grove, Cover::Forest] {
                    wears.extend(lands.iter().map(|site| species(flora, cover, site, r)));
                }
            }
            let (mut pages, mut n) = (Vec::new(), 0);
            for sp in wears {
                for (shape, c) in classes(sp).iter().enumerate() {
                    for (variant, burnt) in (0..c.builds).flat_map(|v| [(v, false), (v, true)]) {
                        if !burnt || sp == Species::Dead {
                            let size = Body::of(&Model::of(&draw_model(&pal, ModelKey { species: sp, variant, shape: shape as u8, burnt }))).size();
                            assert!(field(&mut pages, size.map(|s| (s / UNIT) as u32)).is_some(), "{flora:?}: the book is full at {sp:?}");
                            n += 1;
                        }
                    }
                }
            }
            println!("{flora:?}: {n} models on {} pages", pages.len());
            most = most.max(n);
        }
        assert!(most < ROWS, "{most} models");
    }

    /// A real plant's pictures fit their field level by level (what
    /// `do_moves` writes), packed as BC3 and not.
    #[test]
    fn a_plants_maps_are_the_size_of_its_field() {
        let key = ModelKey { species: nd_procgen::trees::Species::Bush, variant: 0, shape: 0, burnt: false };
        for bc in [true, false] {
            let t = take(&draw(&Palette::default(), key).0, key, bc);
            let leaf = t.row.leaf;
            assert!(leaf.w == 1.0 && leaf.x > 0.2 && (leaf.x - leaf.y).abs().max((leaf.y - leaf.z).abs()) < 0.1 * leaf.y, "white leaves, which turn: {leaf}");
            for k in 0..MAPS {
                assert_eq!(t.maps[k].len() as u32, LEVELS as u32 - halvings(k));
                for (l, data) in t.maps[k].iter().enumerate() {
                    let [w, h] = t.cells.map(|c| (c * CELL) >> (l as u32 + halvings(k)));
                    assert!(w % 4 == 0 && h % 4 == 0, "whole blocks: {w} x {h}");
                    assert_eq!(data.len() as u32, if bc { w * h } else { w * h * texel_bytes(k) }, "map {k}, level {l}");
                }
            }
        }
    }
}
