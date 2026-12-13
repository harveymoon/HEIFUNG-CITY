//! [r37-econ] (audit item 94) The player's sub-zone painted over the ground
//! (an industry kind, a commercial sub-zone): one store for both. Newer
//! entries win; `kind: None` hands the area back to the city over an older
//! one. A bias belongs to the ground, not to the parcel, so it survives the
//! lots being recut.

use glam::Vec2;
use serde::{Deserialize, Serialize};

/// The most area biases kept of each sort; the oldest go first.
pub const MAX_AREA_BIASES: usize = 256;

/// A sub-zone `kind` over `polygon` (None: back to the city's choice).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AreaBias<T> {
    pub polygon: Vec<Vec2>,
    /// (Saved as `kind`; a commercial bias saved before r37 as `sub`.)
    #[serde(alias = "sub")]
    pub kind: Option<T>,
}

/// The bias covering `p` in `list` (newest first): `Some(Some(k))` a
/// sub-zone, `Some(None)` "auto" over an older one, `None` nothing set.
pub fn bias_at<T: Copy>(list: &[AreaBias<T>], p: Vec2) -> Option<Option<T>> {
    list.iter().rev().find(|b| b.polygon.len() >= 3 && crate::geom::point_in_polygon(p, &b.polygon)).map(|b| b.kind)
}

/// Add a bias to `list`, dropping the oldest past [`MAX_AREA_BIASES`].
pub fn push_bias<T>(list: &mut Vec<AreaBias<T>>, polygon: Vec<Vec2>, kind: Option<T>) {
    list.push(AreaBias { polygon, kind });
    if list.len() > MAX_AREA_BIASES {
        let extra = list.len() - MAX_AREA_BIASES;
        list.drain(..extra);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_biases_win_and_the_oldest_go_first() {
        let sq = |x: f32| vec![Vec2::new(x, 0.0), Vec2::new(x + 10.0, 0.0), Vec2::new(x + 10.0, 10.0), Vec2::new(x, 10.0)];
        let mut l: Vec<AreaBias<u8>> = Vec::new();
        push_bias(&mut l, sq(0.0), Some(1));
        push_bias(&mut l, sq(0.0), None);
        assert_eq!(bias_at(&l, Vec2::new(5.0, 5.0)), Some(None));
        assert_eq!(bias_at(&l, Vec2::new(50.0, 5.0)), None);
        for _ in 0..MAX_AREA_BIASES {
            push_bias(&mut l, sq(100.0), Some(2));
        }
        assert_eq!(l.len(), MAX_AREA_BIASES);
        assert_eq!(bias_at(&l, Vec2::new(5.0, 5.0)), None, "the oldest went");
        // An old commercial save's `sub` still loads.
        let old: AreaBias<u8> = ron::from_str("(polygon: [], sub: Some(3))").unwrap();
        assert_eq!(old.kind, Some(3));
    }
}
