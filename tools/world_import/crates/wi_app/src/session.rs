//! Decisions of the app's flow that need no window, so tests can check
//! them: when downloaded data can be used again, and (see
//! [`opened_settings`]) which settings a place that is opened shows.

use wi_convert::ConvertOptions;
use wi_site::Area;

/// The settings to show for a place that was opened, and what to tell
/// the user about them (`None`: its notes record every setting, so moving
/// one slider changes only that).
///
/// A place keeps its own settings where its notes record them. Where they
/// do not (it was made by an earlier version of the tool, or not by the
/// converter), today's defaults are shown and used, and the remark says
/// for which settings: converting it again then changes more than the
/// one slider that was moved.
pub fn opened_settings(notes: &[String]) -> (ConvertOptions, Option<String>) {
    let (opts, missing) = ConvertOptions::recorded_in_notes(notes);
    let remark = if missing.is_empty() {
        None
    } else if missing.len() == ConvertOptions::SETTING_NAMES.len() {
        Some("This place's notes do not record its settings: today's defaults are shown, and changing a setting makes it again with all of them.".to_string())
    } else {
        Some(format!(
            "This place's notes do not record {}: today's defaults are used for {} when a setting is changed.",
            missing.join(" and "),
            if missing.len() == 1 { "it" } else { "them" }
        ))
    };
    (opts, remark)
}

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
    fn an_opened_place_keeps_its_recorded_settings() {
        let own = ConvertOptions { vertical_scale: 1.5, smoothing: 0.25, coast: wi_convert::coast::CoastMode::Keep, osm_guide: false, ..Default::default() };
        // Everything recorded: exactly its settings, nothing to say.
        assert_eq!(opened_settings(&[own.settings_note()]), (own, None));
        // Made before the coast and river-guide settings existed.
        let (o, remark) = opened_settings(&["settings: vertical scale 1.50; smoothing 0.25; detail 1.00; datum sea level".to_string()]);
        assert_eq!((o.vertical_scale, o.smoothing), (1.5, 0.25));
        let remark = remark.unwrap();
        assert!(remark.contains("coast and river guide") && remark.contains("today's defaults"), "{remark}");
        // No settings line: defaults, and the status says so.
        let (o, remark) = opened_settings(&["check: dry land 61%".to_string()]);
        assert_eq!(o, ConvertOptions::default());
        assert!(remark.unwrap().contains("do not record its settings"));
    }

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
