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

/// Every building's paint, by its seed.
#[derive(Clone, Default)]
pub struct Paintwork(Arc<Mutex<BTreeMap<u64, Paint>>>);

impl Paintwork {
    fn table(&self) -> MutexGuard<'_, BTreeMap<u64, Paint>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What the building of `seed` was painted.
    pub fn of(&self, seed: u64) -> Option<Paint> {
        self.table().get(&seed).copied()
    }

    pub fn keep(&self, seed: u64, paint: Paint) {
        self.table().insert(seed, paint);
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

/// Saved as one line of text, `<seed><finish><tone><net>` in hex a building.
impl Serialize for Paintwork {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use std::fmt::Write;
        let table = self.table();
        let mut text = String::with_capacity(table.len() * 25);
        for (seed, p) in table.iter() {
            let gap = if text.is_empty() { "" } else { " " };
            let _ = write!(text, "{gap}{seed:016x}{:06x}{:x}{:x}", p.finish & 0xFF_FFFF, p.tone & 0xF, p.net & 0xF);
        }
        s.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for Paintwork {
    /// (What does not read is left out: that building is painted again.)
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let read = |t: &str| {
            let hex = |a: usize, b: usize| t.get(a..b).and_then(|x| u64::from_str_radix(x, 16).ok());
            (t.len() == 24).then_some(())?;
            Some((hex(0, 16)?, Paint { finish: hex(16, 22)? as u32, tone: hex(22, 23)? as u8, net: hex(23, 24)? as u8 }))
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
        let hurt = w.to_ron().unwrap().replace("00000a00", "00zz0a00");
        assert_eq!(World::from_ron(&hurt).unwrap().paintwork.len(), 1, "a damaged entry is left out, the city loads");
    }
}
