//! OpenStreetMap raster tiles for the map picker, under the OSM tile usage
//! policy (<https://operations.osmfoundation.org/policies/tiles/>):
//! - only the tiles in view are asked for (no prefetch, no bulk);
//! - at most two downloads at a time, with a short pause after each;
//! - every tile is kept on disk (`<worlddata>/tiles/osm/z/x/y.png`) and
//!   read from there afterwards, so a tile is downloaded once;
//! - the User-Agent is the tool's generic one; nothing else identifies the
//!   machine or the person;
//! - the map shows "© OpenStreetMap contributors" (see `map.rs`).
//!
//! The "online" switch turns downloads off: then only cached tiles show.

use eframe::egui;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub const TILE_URL: &str = "https://tile.openstreetmap.org";
pub const MAX_ZOOM: u8 = 19;
const WORKERS: usize = 2;
const MAX_TEXTURES: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileKey {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl TileKey {
    fn cache_key(&self) -> String {
        format!("osm/{}/{}/{}.png", self.z, self.x, self.y)
    }
}

enum Entry {
    Pending,
    Ready { tex: egui::TextureHandle, used: u64 },
    Failed,
}

struct Shared {
    queue: Mutex<Vec<TileKey>>,
    wake: Condvar,
    online: AtomicBool,
    stop: AtomicBool,
    downloaded: AtomicU64,
    from_disk: AtomicU64,
    failed: AtomicU64,
}

pub struct Tiles {
    entries: HashMap<TileKey, Entry>,
    shared: Arc<Shared>,
    rx: Receiver<(TileKey, Result<egui::ColorImage, String>)>,
    frame: u64,
    pub last_error: Option<String>,
}

impl Tiles {
    pub fn new(ctx: &egui::Context, cache: wi_fetch::cache::Cache) -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Vec::new()),
            wake: Condvar::new(),
            online: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            downloaded: AtomicU64::new(0),
            from_disk: AtomicU64::new(0),
            failed: AtomicU64::new(0),
        });
        let (tx, rx) = channel();
        for n in 0..WORKERS {
            let (shared, tx, ctx, cache) = (shared.clone(), tx.clone(), ctx.clone(), cache.clone());
            std::thread::Builder::new().name(format!("osm-tiles-{n}")).spawn(move || worker(shared, tx, ctx, cache)).expect("spawn tile worker");
        }
        Tiles { entries: HashMap::new(), shared, rx, frame: 0, last_error: None }
    }

    pub fn online(&self) -> bool {
        self.shared.online.load(Ordering::Relaxed)
    }

    pub fn set_online(&mut self, on: bool) {
        self.shared.online.store(on, Ordering::Relaxed);
        if on {
            // Let failed tiles try again.
            self.entries.retain(|_, e| !matches!(e, Entry::Failed));
        }
    }

    /// (downloaded, read from disk, failed) this session.
    pub fn counts(&self) -> (u64, u64, u64) {
        (self.shared.downloaded.load(Ordering::Relaxed), self.shared.from_disk.load(Ordering::Relaxed), self.shared.failed.load(Ordering::Relaxed))
    }

    /// Tiles still waiting for a download or disk read.
    pub fn pending(&self) -> usize {
        self.entries.values().filter(|e| matches!(e, Entry::Pending)).count()
    }

    /// Take finished tiles and upload them. Call once per frame first.
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        while let Ok((key, res)) = self.rx.try_recv() {
            match res {
                Ok(img) => {
                    let tex = ctx.load_texture(format!("osm-{}-{}-{}", key.z, key.x, key.y), img, egui::TextureOptions::LINEAR);
                    self.entries.insert(key, Entry::Ready { tex, used: self.frame });
                }
                Err(e) => {
                    self.last_error = Some(e);
                    self.entries.insert(key, Entry::Failed);
                }
            }
        }
    }

    /// The tile's texture if it is loaded; asks for it otherwise.
    pub fn get(&mut self, key: TileKey) -> Option<egui::TextureId> {
        match self.entries.get_mut(&key) {
            Some(Entry::Ready { tex, used }) => {
                *used = self.frame;
                Some(tex.id())
            }
            Some(_) => None,
            None => {
                self.entries.insert(key, Entry::Pending);
                self.shared.queue.lock().unwrap().push(key);
                self.shared.wake.notify_one();
                None
            }
        }
    }

    /// The tile's texture only if already loaded (no request): for drawing a
    /// coarser parent while the right tile loads.
    pub fn peek(&mut self, key: TileKey) -> Option<egui::TextureId> {
        match self.entries.get_mut(&key) {
            Some(Entry::Ready { tex, used }) => {
                *used = self.frame;
                Some(tex.id())
            }
            _ => None,
        }
    }

    /// Forget requests for tiles no longer in view (so panning far does not
    /// download what was flown over) and drop the oldest textures.
    pub fn end_frame(&mut self, wanted: &std::collections::HashSet<TileKey>) {
        {
            let mut q = self.shared.queue.lock().unwrap();
            let before: Vec<TileKey> = q.clone();
            q.retain(|k| wanted.contains(k));
            for k in before.iter().filter(|k| !wanted.contains(k)) {
                self.entries.remove(k);
            }
        }
        let ready = self.entries.values().filter(|e| matches!(e, Entry::Ready { .. })).count();
        if ready > MAX_TEXTURES {
            let mut ages: Vec<(u64, TileKey)> = self.entries.iter().filter_map(|(k, e)| if let Entry::Ready { used, .. } = e { Some((*used, *k)) } else { None }).collect();
            ages.sort_by_key(|a| a.0);
            for (_, k) in ages.into_iter().take(ready - MAX_TEXTURES) {
                self.entries.remove(&k);
            }
        }
    }
}

impl Drop for Tiles {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.wake.notify_all();
    }
}

fn worker(shared: Arc<Shared>, tx: Sender<(TileKey, Result<egui::ColorImage, String>)>, ctx: egui::Context, cache: wi_fetch::cache::Cache) {
    let agent = ureq::AgentBuilder::new().user_agent(wi_fetch::http::USER_AGENT).timeout(Duration::from_secs(20)).build();
    loop {
        let key = {
            let mut q = shared.queue.lock().unwrap();
            loop {
                if shared.stop.load(Ordering::Relaxed) {
                    return;
                }
                // Newest request first: what the user looks at now.
                if let Some(k) = q.pop() {
                    break k;
                }
                q = shared.wake.wait_timeout(q, Duration::from_millis(500)).unwrap().0;
            }
        };
        let res = load(&shared, &agent, &cache, key);
        if res.is_err() {
            shared.failed.fetch_add(1, Ordering::Relaxed);
        }
        if tx.send((key, res)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

fn load(shared: &Shared, agent: &ureq::Agent, cache: &wi_fetch::cache::Cache, key: TileKey) -> Result<egui::ColorImage, String> {
    let ck = key.cache_key();
    if let Some(bytes) = cache.get("tiles", &ck) {
        if let Ok(img) = decode_png(&bytes) {
            shared.from_disk.fetch_add(1, Ordering::Relaxed);
            return Ok(img);
        }
    }
    if !shared.online.load(Ordering::Relaxed) {
        return Err("offline: tile not in the cache".into());
    }
    let url = format!("{TILE_URL}/{}/{}/{}.png", key.z, key.x, key.y);
    let resp = agent.get(&url).call().map_err(|e| format!("map tile {}/{}/{}: {e}", key.z, key.x, key.y))?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut resp.into_reader().take(4 << 20), &mut bytes).map_err(|e| e.to_string())?;
    let img = decode_png(&bytes)?;
    cache.put("tiles", &ck, &bytes).map_err(|e| e.to_string())?;
    shared.downloaded.fetch_add(1, Ordering::Relaxed);
    // Be gentle with the volunteer-run servers.
    std::thread::sleep(Duration::from_millis(80));
    Ok(img)
}

use std::io::Read as _;

/// Any 8-bit PNG (OSM serves palette and RGB tiles) to an egui image.
pub fn decode_png(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; reader.output_buffer_size().ok_or("png too large")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let data = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => data.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Indexed => return Err("indexed png not expanded".into()),
    };
    if rgba.len() != w * h * 4 {
        return Err("png size mismatch".into());
    }
    Ok(egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}
