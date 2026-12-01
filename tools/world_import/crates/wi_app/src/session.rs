//! Decisions of the app's flow that need no window, so tests can check
//! them: when downloaded data can be used again, and (see
//! [`opened_settings`]) which settings a place that is opened shows.

use wi_site::Area;

/// What a set of downloaded data was fetched with.
#[derive(Clone, Debug, PartialEq)]
pub struct FetchedWith {
    pub area: Area,
    /// OpenStreetMap's waterways were asked for (whether or not the server
    /// answered).
    pub osm: bool,
}

impl FetchedWith {
    /// Can this data make `area` with (`want_osm`) or without the
    /// OpenStreetMap river guide? Data fetched without the waterways never
    /// serves a conversion that wants them: converting it would say "not
    /// available" although nobody asked. Data fetched with them serves
    /// both (the converter ignores them when the guide is off).
    pub fn serves(&self, area: &Area, want_osm: bool) -> bool {
        self.area == *area && (self.osm || !want_osm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_fetched_without_waterways_is_not_reused_for_the_guide() {
        let area = Area::new(40.715, 0.78, 10_800.0);
        let without = FetchedWith { area: area.clone(), osm: false };
        let with = FetchedWith { area: area.clone(), osm: true };
        // Untick, make, tick again: the data on hand has no waterways.
        assert!(without.serves(&area, false));
        assert!(!without.serves(&area, true));
        // Fetched with them: good for both settings.
        assert!(with.serves(&area, true) && with.serves(&area, false));
        // Another area, or the same centre with another far radius: never.
        assert!(!with.serves(&Area::new(40.715, 0.79, 10_800.0), false));
        let mut far = area.clone();
        far.far_radius_m += 1000.0;
        assert!(!with.serves(&far, true));
    }
}
