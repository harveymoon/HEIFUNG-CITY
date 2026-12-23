//! [r42-look] What each building was painted, kept with the city.
//!
//! The renderer gives every building a coat of its own: the one least like
//! those of the older buildings around it (`nd_procgen::buildings::coat`).
//! Who stood there that day is history: picked again after a demolition or
//! an upgrade next door, the coats of a fifth to a half of a district came
//! out in other colors. So the pick itself is saved, under the building's
//! own seed (a rebuilt one has a new seed and is painted anew), and a load
//! reads it back. A save from before has none: its buildings are painted
//! when it is first drawn, and keep that.
//!
//! [r43-color] The same goes for its style: which of its zone's styles a
//! building is drawn in is weighed by the neighbors it had when it went up
//! (`nd_procgen::buildings::StyleBook`), so those are kept beside the paint
//! ([`Beside`]) and a load weighs the same ones again.
//!
//! Only the renderer writes here and nothing in the simulation reads it:
//! every copy of a city (the screen's, the sim thread's) shares the one
//! table, writing to it is no edit of the city, and `World::fingerprint`
//! leaves it out.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// The name of `World`'s field, for `World::fingerprint`.
pub(crate) const FIELD: &str = "paintwork:";

/// One building's pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint {
    /// The finish, by its color on the menu (`0xRRGGBB`): a finish added to
    /// a menu later moves nobody's.
    pub finish: u32,
    /// Which of the finish's tones.
    pub tone: u8,
    /// Its contractor's netting while it is a tower going up.
    pub net: u8,
}

/// One neighbor a building's style was weighed against: that neighbor's
/// style (its place in the save order of `Style`) and how far off it stood.
pub type Beside = (u16, f32);

/// What is kept of one building.
#[derive(Clone, Default)]
struct Kept {
    /// (`None`: a kind of building that has no coat, a shack or a service.)
    paint: Option<Paint>,
    /// (`None`: a save from before, its style is weighed anew.)
    beside: Option<Arc<[Beside]>>,
}

/// Every building's paint and neighbors, by its seed.
#[derive(Clone, Default)]
pub struct Paintwork(Arc<Mutex<BTreeMap<u64, Kept>>>);

impl Paintwork {
    fn table(&self) -> MutexGuard<'_, BTreeMap<u64, Kept>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What the building of `seed` was painted.
    pub fn of(&self, seed: u64) -> Option<Paint> {
        self.table().get(&seed).and_then(|k| k.paint)
    }

    pub fn keep(&self, seed: u64, paint: Paint) {
        self.table().entry(seed).or_default().paint = Some(paint);
    }

    /// The neighbors the style of the building of `seed` was weighed against.
    pub fn beside(&self, seed: u64) -> Option<Arc<[Beside]>> {
        self.table().get(&seed).and_then(|k| k.beside.clone())
    }

    pub fn keep_beside(&self, seed: u64, beside: impl IntoIterator<Item = Beside>) {
        self.table().entry(seed).or_default().beside = Some(beside.into_iter().collect());
    }

    /// Forget the buildings `stands` says no to.
    pub fn retain(&self, stands: impl Fn(u64) -> bool) {
        self.table().retain(|seed, _| stands(*seed));
    }

    pub fn len(&self) -> usize {
        self.table().len()
    }

    pub fn is_empty(&self) -> bool {
        self.table().is_empty()
    }
}

impl std::fmt::Debug for Paintwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Paintwork({})", self.len())
    }
}

/// Saved as one line of text, `<seed><finish><tone><net>:<style><distance>...`
/// in hex a building (the distance to the bit: the pick must come out the
/// same); without the paint or from the colon on where there is none.
impl Serialize for Paintwork {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use std::fmt::Write;
        let table = self.table();
        let mut text = String::with_capacity(table.len() * 96);
        for (seed, k) in table.iter() {
            let gap = if text.is_empty() { "" } else { " " };
            let _ = write!(text, "{gap}{seed:016x}");
            if let Some(p) = &k.paint {
                let _ = write!(text, "{:06x}{:x}{:x}", p.finish & 0xFF_FFFF, p.tone & 0xF, p.net & 0xF);
            }
            if let Some(beside) = &k.beside {
                text.push(':');
                for (style, distance) in beside.iter() {
                    let _ = write!(text, "{:03x}{:08x}", style & 0xFFF, distance.to_bits());
                }
            }
        }
        s.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for Paintwork {
    /// (What does not read is left out: that building is picked again.)
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let hex = |t: &str, a: usize, b: usize| t.get(a..b).and_then(|x| u64::from_str_radix(x, 16).ok());
        let read = |t: &str| {
            let (head, tail) = t.split_once(':').map_or((t, None), |(h, t)| (h, Some(t)));
            let paint = match head.len() {
                16 => None,
                24 => Some(Paint { finish: hex(head, 16, 22)? as u32, tone: hex(head, 22, 23)? as u8, net: hex(head, 23, 24)? as u8 }),
                _ => return None,
            };
            let beside = match tail {
                Some(t) if t.len() % 11 == 0 => Some((0..t.len() / 11).map(|i| Some((hex(t, i * 11, i * 11 + 3)? as u16, f32::from_bits(hex(t, i * 11 + 3, i * 11 + 11)? as u32)))).collect::<Option<Arc<[Beside]>>>()?),
                Some(_) => return None,
                None => None,
            };
            Some((hex(head, 0, 16)?, Kept { paint, beside }))
        };
        let table = String::deserialize(d)?.split(' ').filter_map(read).collect();
        Ok(Paintwork(Arc::new(Mutex::new(table))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{World, WorldConfig};

    /// The paint is saved and read back, shared by the city's copies, and no
    /// part of what the simulation is compared by; a city never drawn saves
    /// as it did before.
    #[test]
    fn paint_is_saved_and_is_not_simulation() {
        let w = World::new(WorldConfig::default());
        let bare = w.to_ron().unwrap();
        assert!(!bare.contains(FIELD), "nothing painted, nothing saved");
        let before = w.fingerprint().unwrap();
        let copy = w.exact_copy();
        let a = Paint { finish: 0x9A5644, tone: 2, net: 5 };
        let b = Paint { finish: 0x00000A, tone: 0, net: 0 };
        copy.paintwork.keep(u64::MAX - 3, a);
        copy.paintwork.keep(7, b);
        assert_eq!(w.paintwork.of(7), Some(b), "the copies share it");
        assert_eq!(w.fingerprint().unwrap(), before, "no part of the simulation");
        for text in [w.to_ron().unwrap(), w.to_save_ron().unwrap()] {
            let back = World::from_ron(&text).unwrap();
            assert_eq!((back.paintwork.of(u64::MAX - 3), back.paintwork.of(7), back.paintwork.len()), (Some(a), Some(b), 2));
            back.paintwork.retain(|s| s == 7);
            assert_eq!((back.paintwork.len(), w.paintwork.len()), (1, 2), "a loaded city has its own");
        }
        // [r43-color] And the neighbors it was styled among, to the bit; a
        // line from before has none.
        let among = [(3u16, 12.345_678f32), (4000, 0.1)];
        copy.paintwork.keep_beside(9, among);
        copy.paintwork.keep_beside(7, []);
        assert_eq!(w.fingerprint().unwrap(), before, "no part of the simulation");
        let back = World::from_ron(&w.to_save_ron().unwrap()).unwrap();
        assert_eq!(back.paintwork.beside(9).as_deref(), Some(&among[..]));
        assert_eq!((back.paintwork.of(9), back.paintwork.of(7), back.paintwork.beside(7).map(|b| b.len())), (None, Some(b), Some(0)));
        assert_eq!((back.paintwork.beside(u64::MAX - 3), back.paintwork.len()), (None, 3), "none kept, none made up");
        copy.paintwork.retain(|s| s != 9);
        let hurt = w.to_ron().unwrap().replace("00000a00", "00zz0a00");
        assert_eq!(World::from_ron(&hurt).unwrap().paintwork.len(), 1, "a damaged entry is left out, the city loads");
    }
}
