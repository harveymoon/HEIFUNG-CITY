//! How much of a building's windows are lit, from who is inside and what
//! they are doing. The renderer marks every window light with a rank (see
//! `buildings::parts::window_light`) and lights the windows whose rank is
//! below the share computed here, so a building fills up window by window
//! as people come home and goes dark as they fall asleep.

/// Who is in a building right now, and what it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Occupancy {
    /// Homes in the building.
    pub homes: u16,
    /// Jobs in the building.
    pub jobs: u16,
    /// Residents at home and awake.
    pub awake_home: u16,
    /// Residents at home asleep.
    pub asleep_home: u16,
    /// [r20-scene] Residents out (their home is here, they are not in it).
    pub away_home: u16,
    /// Workers inside.
    pub staff_in: u16,
    /// Customers and guests inside.
    pub visitors: u16,
    /// Inside its opening hours (a business), or always (no business).
    pub open: bool,
    /// Hour of day, `0..24`.
    pub hour: f32,
    /// Share of the building's power demand met, `0..1`.
    pub powered: f32,
}

/// Average household size used to turn people at home into lit rooms.
const PEOPLE_PER_HOME: f32 = 1.6;

/// [r20-scene] (PD8) How much a home with only sleepers in it still shows
/// at `hour`: before midnight somebody else in the flat is up, a television
/// or a hall lamp is on, so a block going to bed dims over the evening
/// instead of going black at 22:00 (the sim sends half of a town to bed
/// between 21:00 and 23:00: `nd_sim::citizens::night_for`); after midnight
/// only a night light or two. Falls 0.5 at 21:00 to 0.12 at midnight, 0.07
/// from 01:00 to dawn.
fn sleeper_glow(hour: f32) -> f32 {
    match hour {
        h if (18.0..21.0).contains(&h) => 0.5,
        h if h >= 21.0 => 0.5 - (h - 21.0) / 3.0 * 0.38,
        h if h < 1.0 => 0.12 - h * 0.05,
        _ => 0.07,
    }
}

/// [r20-scene] (PD8) How much a home whose people are all out shows at
/// `hour`: a lamp left on for coming home in the evening (0.3 from 18:00
/// to 22:00, easing to 0.04 by 01:00), else nothing to speak of. On the
/// day-82 city half the residents are out of their homes at 22:00.
fn away_glow(hour: f32) -> f32 {
    match hour {
        h if (18.0..22.0).contains(&h) => 0.3,
        h if h >= 22.0 => 0.3 - (h - 22.0) / 3.0 * 0.26,
        h if h < 1.0 => 0.04,
        _ => 0.0,
    }
}

/// [r20-scene] (PD8) How much of a closed, empty workplace stays lit at
/// `hour`: shop windows, foyers, stairwells and the late cleaners carry
/// the street through the evening (0.16 from 17:30 to 22:00, easing to the
/// security lights' 0.05 by midnight); in the small hours and by day 0.05.
fn after_hours(hour: f32) -> f32 {
    match hour {
        h if (17.5..22.0).contains(&h) => 0.16,
        h if h >= 22.0 => 0.16 - (h - 22.0) / 2.0 * 0.11,
        _ => 0.05,
    }
}

/// Share of a building's windows lit, `0..1`.
///
/// - Homes: a lit room in every home with somebody awake in it (people at
///   home spread over the homes: `1 - e^(-awake / homes)` of them have
///   someone up), fewer lamps in broad daylight; homes with only sleepers
///   glow by the hour ([`sleeper_glow`]: falling through the late night),
///   and homes whose people are out keep a lamp on in the evening
///   ([`away_glow`]);
///   nobody home, dark.
/// - Workplaces: lit in proportion to the staff in, plus customers while
///   open; a closed, empty one keeps its shop windows and stairs lit in the
///   evening and a security light or two at night ([`after_hours`]).
/// - Buildings with neither (plants, depots, parks): lit.
/// - Everything dims with the power share and is dark without power.
///
/// [r20-scene] (PD8) Was a share of people over `homes x 1.6` with sleepers
/// at 0.06: on Harvey's day-82 city the mean lit share at 22:00 was 0.21,
/// hardly over the daytime 0.15, and 61 % of buildings were under a tenth
/// lit, so the wide night views read dim. Render side only: the sim's
/// people are untouched.
pub fn lit_share(o: &Occupancy) -> f32 {
    let power = o.powered.clamp(0.0, 1.0);
    if power < 0.05 {
        return 0.0;
    }
    let day = (6.5..18.0).contains(&o.hour);
    let home = if o.homes > 0 {
        let homes = o.homes as f32;
        let up = 1.0 - (-(o.awake_home as f32) / homes).exp();
        let abed = (1.0 - (-(o.asleep_home as f32) / homes).exp()) * (1.0 - up);
        let away = (1.0 - (-(o.away_home as f32) / homes).exp()) * (1.0 - up - abed).max(0.0);
        // A lamp or two stays on in any occupied block (hall lights, night
        // owls), so a sleeping block is dim rather than black.
        let anyone = if o.awake_home + o.asleep_home > 0 { 0.06 } else { 0.0 };
        (anyone + up * if day { 0.45 } else { 0.95 } + abed * sleeper_glow(o.hour) + away * away_glow(o.hour)).min(1.0)
    } else {
        0.0
    };
    let work = if o.jobs > 0 {
        let staff = (o.staff_in as f32 / o.jobs as f32).min(1.0);
        if o.staff_in == 0 && !(o.open && o.visitors > 0) {
            after_hours(o.hour)
        } else {
            let custom = if o.open { (o.visitors as f32 / (o.jobs as f32 * 2.0)).min(1.0) * 0.25 } else { 0.0 };
            (0.3 + 0.55 * staff + custom).min(1.0)
        }
    } else {
        0.0
    };
    let share = match (o.homes > 0, o.jobs > 0) {
        (false, false) => 1.0,
        (true, false) => home,
        (false, true) => work,
        (true, true) => {
            let wh = o.homes as f32 * PEOPLE_PER_HOME;
            let wj = o.jobs as f32;
            (home * wh + work * wj) / (wh + wj)
        }
    };
    share * (0.25 + 0.75 * power)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(awake: u16, asleep: u16, hour: f32) -> Occupancy {
        Occupancy { homes: 10, awake_home: awake, asleep_home: asleep, open: true, hour, powered: 1.0, ..Default::default() }
    }

    #[test]
    fn homes_light_up_when_people_are_in_and_awake() {
        let evening = lit_share(&home(14, 0, 20.5));
        let asleep = lit_share(&home(0, 16, 2.0));
        let empty = lit_share(&home(0, 0, 20.5));
        let noon = lit_share(&home(14, 0, 12.0));
        assert!(evening > 0.7, "awake households in the evening: {evening}");
        assert!(asleep < 0.15 && asleep > 0.0, "everyone asleep: a night light or two, {asleep}");
        assert_eq!(empty, 0.0, "nobody home");
        assert!(noon < evening, "fewer lamps on at noon");
        assert!(lit_share(&home(4, 0, 21.0)) < evening, "more people home, more windows");
    }

    /// [r20-scene] (PD8) A block reads lived in through the evening and
    /// dims through the late night: with the day-82 city's people at home
    /// (a third of the residents awake and two in five asleep at 22:00), a
    /// fifth of a block was lit; now nearer half, falling to about a tenth
    /// by 02:00.
    #[test]
    fn evenings_read_lived_in_and_dim_through_the_night() {
        let at = |awake: u16, asleep: u16, hour: f32| lit_share(&home(awake, asleep, hour));
        let (eight, ten, eleven, two) = (at(7, 1, 20.0), at(3, 5, 22.0), at(1, 7, 23.0), at(0, 7, 2.0));
        assert!(eight > 0.5, "20:00, most home and up: {eight}");
        assert!(ten > 0.35, "22:00, half gone to bed: {ten}");
        assert!(eight > ten && ten > eleven && eleven > two, "falls through the night: {eight} {ten} {eleven} {two}");
        assert!(two < 0.15 && two > 0.0, "02:00: night lights, {two}");
        let out = |hour: f32| lit_share(&Occupancy { away_home: 16, ..home(0, 0, hour) });
        assert!(out(20.0) > 0.15 && out(3.0) == 0.0, "everyone out: a lamp left on in the evening, none at 03:00: {} {}", out(20.0), out(3.0));
        let shop = |hour: f32| lit_share(&Occupancy { jobs: 8, open: false, hour, powered: 1.0, ..Default::default() });
        assert!(shop(20.0) > shop(1.0) && shop(20.0) < 0.25, "a closed shop keeps its window lit in the evening: {} vs {}", shop(20.0), shop(1.0));
    }

    #[test]
    fn workplaces_follow_staff_and_opening_hours() {
        let shop = |staff: u16, visitors: u16, open: bool| lit_share(&Occupancy { jobs: 8, staff_in: staff, visitors, open, hour: 15.0, powered: 1.0, ..Default::default() });
        assert!(shop(8, 10, true) > 0.85, "open and staffed");
        assert!(shop(2, 0, false) > 0.3, "staff in after hours keep some lights on");
        assert!(shop(0, 0, false) < 0.1, "closed and empty: security lights only");
        assert!(shop(8, 10, true) > shop(2, 0, true));
    }

    #[test]
    fn power_and_infrastructure() {
        let plant = Occupancy { open: true, hour: 23.0, powered: 1.0, ..Default::default() };
        assert_eq!(lit_share(&plant), 1.0, "no homes or jobs: lit");
        let dark = Occupancy { powered: 0.0, ..home(14, 0, 21.0) };
        assert_eq!(lit_share(&dark), 0.0, "no power, no light");
        let brown = Occupancy { powered: 0.4, ..home(14, 0, 21.0) };
        assert!(lit_share(&brown) < lit_share(&home(14, 0, 21.0)));
        let mixed = Occupancy { homes: 10, jobs: 10, awake_home: 16, staff_in: 0, open: false, hour: 22.0, powered: 1.0, ..Default::default() };
        let s = lit_share(&mixed);
        assert!(s > 0.3 && s < 1.0, "flats over a closed shop: {s}");
    }
}
