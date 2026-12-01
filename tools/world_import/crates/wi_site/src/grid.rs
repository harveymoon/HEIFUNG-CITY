//! Regular grids in the local frame.
//!
//! Grids are *node-registered*: sample `(i, j)` sits exactly at
//! `(origin_x + i·spacing, origin_y + j·spacing)` in local metres, and
//! `origin` is the south-west sample. Storage is row-major from south to
//! north: `index = j·nx + i` (i east, j north). A map of side `S` at spacing
//! `d` has `S/d + 1` samples a side, the outer ones exactly on the edges, the
//! same way the game's landscape raster samples its square.

use serde::{Deserialize, Serialize};

/// Where a grid's samples sit.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridSpec {
    /// Local x (east) of sample (0, 0), metres.
    pub origin_x: f64,
    /// Local y (north) of sample (0, 0), metres.
    pub origin_y: f64,
    pub spacing_m: f64,
    pub nx: u32,
    pub ny: u32,
}

impl GridSpec {
    /// A square grid centred on the origin covering `[-size/2, size/2]²`.
    /// `size_m` should be a multiple of `spacing_m`.
    pub fn centered(size_m: f64, spacing_m: f64) -> Self {
        let n = (size_m / spacing_m).round() as u32 + 1;
        let half = (n - 1) as f64 * spacing_m / 2.0;
        GridSpec { origin_x: -half, origin_y: -half, spacing_m, nx: n, ny: n }
    }

    pub fn len(&self) -> usize {
        self.nx as usize * self.ny as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn index(&self, i: u32, j: u32) -> usize {
        j as usize * self.nx as usize + i as usize
    }

    /// Local position of sample (i, j).
    pub fn pos(&self, i: u32, j: u32) -> (f64, f64) {
        (self.origin_x + i as f64 * self.spacing_m, self.origin_y + j as f64 * self.spacing_m)
    }

    /// Width and height covered, sample centre to sample centre.
    pub fn extent(&self) -> (f64, f64) {
        ((self.nx.max(1) - 1) as f64 * self.spacing_m, (self.ny.max(1) - 1) as f64 * self.spacing_m)
    }
}

/// A value type a grid can store: fixed size, little-endian on disk.
pub trait Sample: Copy + Default + PartialEq + std::fmt::Debug {
    const DTYPE: DType;
    fn put(self, out: &mut Vec<u8>);
    fn get(b: &[u8]) -> Self;
}

/// Element type of a binary section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DType {
    U8,
    U16,
    F32,
    /// Not a grid: a section with its own record layout (rivers).
    Records,
}

impl DType {
    pub fn size(self) -> usize {
        match self {
            DType::U8 | DType::Records => 1,
            DType::U16 => 2,
            DType::F32 => 4,
        }
    }
}

impl Sample for u8 {
    const DTYPE: DType = DType::U8;
    fn put(self, out: &mut Vec<u8>) {
        out.push(self)
    }
    fn get(b: &[u8]) -> Self {
        b[0]
    }
}

impl Sample for u16 {
    const DTYPE: DType = DType::U16;
    fn put(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes())
    }
    fn get(b: &[u8]) -> Self {
        u16::from_le_bytes([b[0], b[1]])
    }
}

impl Sample for f32 {
    const DTYPE: DType = DType::F32;
    fn put(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes())
    }
    fn get(b: &[u8]) -> Self {
        f32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }
}

/// A grid of samples.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid<T> {
    pub spec: GridSpec,
    pub data: Vec<T>,
}

impl<T: Sample> Grid<T> {
    pub fn filled(spec: GridSpec, v: T) -> Self {
        Grid { spec, data: vec![v; spec.len()] }
    }

    pub fn get(&self, i: u32, j: u32) -> T {
        self.data[self.spec.index(i, j)]
    }

    pub fn set(&mut self, i: u32, j: u32, v: T) {
        let k = self.spec.index(i, j);
        self.data[k] = v;
    }

    /// Little-endian bytes of the samples, in storage order.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len() * T::DTYPE.size());
        for v in &self.data {
            v.put(&mut out);
        }
        out
    }

    pub fn from_bytes(spec: GridSpec, bytes: &[u8]) -> anyhow::Result<Self> {
        let size = T::DTYPE.size();
        anyhow::ensure!(bytes.len() == spec.len() * size, "grid bytes {} != {} x {}", bytes.len(), spec.len(), size);
        Ok(Grid { spec, data: bytes.chunks_exact(size).map(T::get).collect() })
    }
}

impl Grid<f32> {
    /// Bilinear sample at local (x, y); clamps to the grid's edge.
    pub fn sample(&self, x: f64, y: f64) -> f32 {
        let s = &self.spec;
        let fx = ((x - s.origin_x) / s.spacing_m).clamp(0.0, (s.nx - 1) as f64);
        let fy = ((y - s.origin_y) / s.spacing_m).clamp(0.0, (s.ny - 1) as f64);
        let (i0, j0) = (fx.floor() as u32, fy.floor() as u32);
        let (i1, j1) = ((i0 + 1).min(s.nx - 1), (j0 + 1).min(s.ny - 1));
        let (tx, ty) = ((fx - i0 as f64) as f32, (fy - j0 as f64) as f32);
        let a = self.get(i0, j0) + (self.get(i1, j0) - self.get(i0, j0)) * tx;
        let b = self.get(i0, j1) + (self.get(i1, j1) - self.get(i0, j1)) * tx;
        a + (b - a) * ty
    }
}
