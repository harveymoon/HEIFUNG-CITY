//! [stories] District stories: a named preset with a short backstory that
//! sets a district's architecture (homes look, shops look, industry
//! sub-zone, Historic freeze, height limit) and its own policies (district
//! taxes and levers, [`Policies`]). The player picks a story for a district
//! and may fine-tune its policy dials and height limit; the building types
//! only change by switching the story.
//!
//! [r25-stories] Everything a story is lives in one place, its
//! `StoryDef` row in `story_defs.rs` (looks, styles, height limit,
//! policies, street kit, night palette, skyline, gameplay factors); the
//! methods here read it.
//!
//! What each policy does in the sim (`world/stories.rs`): every amount
//! moves through the ledger's door (`World::pay_city`/`city_pays`), on the
//! city's books as district levies or district spending.

use crate::districts::{CommercialSpec, District, ResidentialSpec};
use crate::industry::IndustryKind;
use serde::{Deserialize, Serialize};

/// Highest share of residents' rent the city may pay in a district.
pub const MAX_RENT_SUPPORT: f32 = 0.5;
/// Highest levy on nightlife or industrial takings.
pub const MAX_LEVY: f32 = 0.2;
/// Highest heritage grant, dollars a building a day.
pub const MAX_HERITAGE_GRANT: f32 = 100.0;
/// Business-rate range on shops' and offices' takings: relief below 0.
pub const MIN_BUSINESS_RATE: f32 = -0.05;
pub const MAX_BUSINESS_RATE: f32 = 0.10;
/// Hours a late licence keeps nightlife open past its usual close.
pub const LATE_HOURS: u8 = 2;

/// A district's own taxes and levers. All zero/off is no policy at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Policies {
    /// Share of residents' rent the city pays them back (student or key
    /// worker rent support). Supported homes look cheaper to people
    /// choosing where to live.
    #[serde(default)]
    pub rent_support: f32,
    /// Noise and alcohol levy: share of venues' and bars' takings to the city.
    #[serde(default)]
    pub nightlife_levy: f32,
    /// Late licence: venues and bars open `LATE_HOURS` longer; the
    /// residents hear it (a little mood a night).
    #[serde(default)]
    pub late_hours: bool,
    /// Pollution levy: share of industry's takings to the city; operators
    /// fit filters, so the district's dirty plants foul less.
    #[serde(default)]
    pub pollution_levy: f32,
    /// Heritage grant: dollars a day the city pays the owner of each
    /// standing building for its upkeep; the buildings wear more slowly.
    #[serde(default)]
    pub heritage_grant: f32,
    /// Business rate on shops' and offices' takings: a levy above 0, relief
    /// (the city pays) below.
    #[serde(default)]
    pub business_rate: f32,
    /// Bed levy: share of a hotel night added to the tourist tax here.
    #[serde(default)]
    pub bed_levy: f32,
    /// [r25-dense] (Harvey's answer 7) Air rights, as in New York: a
    /// supertall here must buy the neighbouring blocks' air rights (every
    /// building against its site must be for sale, and is paid a share of
    /// its price) before it rises. Off: no such need. Not a levy, so not in
    /// the books' rows (`Policy`); the District panel's toggle.
    #[serde(default)]
    pub air_rights: bool,
    /// [r29-cycling] Montreal's rule: no right turn on red for cyclists here
    /// (nor straight on at the top of a T), as Montreal island bans right on
    /// red for everyone. Off, as in most of Europe: they may, giving way to
    /// walkers and to traffic with the green (`World::red_give_way`). Bold
    /// riders turn right on red anyway, as an offence. Not a levy.
    #[serde(default)]
    pub no_bike_turn_on_red: bool,
}

/// One policy dial, for the books and the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Policy {
    RentSupport,
    NightlifeLevy,
    LateHours,
    PollutionLevy,
    HeritageGrant,
    BusinessRate,
    BedLevy,
}

/// Number of [`Policy`]s: the district books' row length.
pub const POLICIES: usize = 7;

impl Policy {
    pub const ALL: [Policy; POLICIES] = [Policy::RentSupport, Policy::NightlifeLevy, Policy::LateHours, Policy::PollutionLevy, Policy::HeritageGrant, Policy::BusinessRate, Policy::BedLevy];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Policy::RentSupport => "rent support",
            Policy::NightlifeLevy => "noise & alcohol levy",
            Policy::LateHours => "late licence",
            Policy::PollutionLevy => "pollution levy",
            Policy::HeritageGrant => "heritage grant",
            Policy::BusinessRate => "business rate",
            Policy::BedLevy => "bed levy",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Policy::RentSupport => "rent_support",
            Policy::NightlifeLevy => "nightlife_levy",
            Policy::LateHours => "late_hours",
            Policy::PollutionLevy => "pollution_levy",
            Policy::HeritageGrant => "heritage_grant",
            Policy::BusinessRate => "business_rate",
            Policy::BedLevy => "bed_levy",
        }
    }

    /// What it does, for the UI's hover.
    pub fn help(self) -> &'static str {
        match self {
            Policy::RentSupport => "The city pays residents back this share of their rent (student or key-worker support). Homes here look cheaper to people choosing where to live, and more homes go up.",
            Policy::NightlifeLevy => "Venues and bars pay this share of their takings to the city. Fewer new venues open here.",
            Policy::LateHours => "Venues and bars stay open two hours later: more custom, but residents hear it (a little mood a night). Nightlife builds here more readily.",
            Policy::PollutionLevy => "Industry pays this share of its takings to the city and fits filters: its plants foul the neighbours less. Less industry opens here.",
            Policy::HeritageGrant => "The city pays each building's owner this much a day for upkeep: buildings here wear more slowly.",
            Policy::BusinessRate => "Shops and offices pay this share of their takings on top of business tax; below zero the city pays them (relief). Relief draws shops, a levy puts them off.",
            Policy::BedLevy => "Added to the tourist tax on every hotel night here.",
        }
    }

    /// `(min, max)` of the dial (the late licence is on or off).
    pub fn range(self) -> (f32, f32) {
        match self {
            Policy::RentSupport => (0.0, MAX_RENT_SUPPORT),
            Policy::NightlifeLevy | Policy::PollutionLevy | Policy::BedLevy => (0.0, MAX_LEVY),
            Policy::LateHours => (0.0, 1.0),
            Policy::HeritageGrant => (0.0, MAX_HERITAGE_GRANT),
            Policy::BusinessRate => (MIN_BUSINESS_RATE, MAX_BUSINESS_RATE),
        }
    }

    /// A share (shown in %) rather than dollars or a switch.
    pub fn is_share(self) -> bool {
        !matches!(self, Policy::LateHours | Policy::HeritageGrant)
    }

    pub fn parse(s: &str) -> Option<Policy> {
        let s = s.trim().to_ascii_lowercase();
        Policy::ALL.into_iter().find(|p| p.key() == s || p.label() == s)
    }
}

impl Policies {
    /// The dial's value (the late licence as 0 or 1).
    pub fn get(&self, p: Policy) -> f32 {
        match p {
            Policy::RentSupport => self.rent_support,
            Policy::NightlifeLevy => self.nightlife_levy,
            Policy::LateHours => self.late_hours as u8 as f32,
            Policy::PollutionLevy => self.pollution_levy,
            Policy::HeritageGrant => self.heritage_grant,
            Policy::BusinessRate => self.business_rate,
            Policy::BedLevy => self.bed_levy,
        }
    }

    /// Set a dial, clamped to its range.
    pub fn set(&mut self, p: Policy, v: f32) {
        let (lo, hi) = p.range();
        let v = if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
        match p {
            Policy::RentSupport => self.rent_support = v,
            Policy::NightlifeLevy => self.nightlife_levy = v,
            Policy::LateHours => self.late_hours = v >= 0.5,
            Policy::PollutionLevy => self.pollution_levy = v,
            Policy::HeritageGrant => self.heritage_grant = v,
            Policy::BusinessRate => self.business_rate = v,
            Policy::BedLevy => self.bed_levy = v,
        }
    }

    /// Every dial within its range (a hand-edited save, the API).
    pub fn clamped(mut self) -> Self {
        for p in Policy::ALL {
            self.set(p, self.get(p));
        }
        self
    }

    pub fn is_none(&self) -> bool {
        Policy::ALL.iter().all(|p| self.get(*p) == 0.0)
    }

    /// The dial's value in words ("25%", "$40/building/day", "on").
    pub fn value_label(&self, p: Policy) -> String {
        let v = self.get(p);
        match p {
            Policy::LateHours => if self.late_hours { "on".into() } else { "off".into() },
            Policy::HeritageGrant => format!("${v:.0}/building/day"),
            Policy::BusinessRate if v < 0.0 => format!("{:.0}% relief", -v * 100.0),
            _ => format!("{:.0}%", v * 100.0),
        }
    }

    /// The dials that are set, in words: "rent support 25%, late licence on".
    pub fn summary(&self) -> String {
        let v: Vec<String> = Policy::ALL.iter().filter(|p| self.get(**p) != 0.0).map(|p| format!("{} {}", p.label(), self.value_label(*p))).collect();
        if v.is_empty() {
            "no district taxes".into()
        } else {
            v.join(", ")
        }
    }

    /// How readily new buildings of `lu` go up here, from the policies
    /// (1 = as anywhere): support and relief draw, levies put off.
    pub fn pull(&self, lu: crate::zoning::LandUse) -> f32 {
        use crate::zoning::LandUse;
        let p = match lu {
            LandUse::Residential => (1.0 + self.rent_support) * if self.late_hours { 0.95 } else { 1.0 },
            LandUse::Commercial => 1.0 - 4.0 * self.business_rate,
            LandUse::Entertainment => (1.0 - 2.5 * self.nightlife_levy) * if self.late_hours { 1.2 } else { 1.0 },
            LandUse::Industrial => 1.0 - 2.5 * self.pollution_levy,
            _ => 1.0,
        };
        p.clamp(0.5, 1.5)
    }
}

/// What a story sets: its architecture and its starting policies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub residential: Option<ResidentialSpec>,
    pub commercial: Option<CommercialSpec>,
    pub industry: Option<IndustryKind>,
    pub historic: bool,
    pub height_limit: Option<f32>,
    pub policies: Policies,
}

/// A district's story.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Story {
    Capsule,
    EcoVillage,
    WalledQuarter,
    AfterglowMile,
    FoundersCampus,
    OldTownCharter,
    QuietAcres,
    Promenade,
    /// [r25-stories] The Empire District, a New York story; it replaced
    /// Foundry Row (Harvey 2026-12-01), whose saves load as it.
    #[serde(alias = "FoundryRow")]
    EmpireDistrict,
    LanternLanes,
    Shantytown,
    NeoTokyoHeights,
}

impl Story {
    /// [r34-offroad] The upmarket stories (Harvey 2026-12-03: "fancy
    /// districts cant zone on it"): no lot in their districts zones along a
    /// gravel road or dirt track (`World::track_refusal`).
    pub fn upmarket(self) -> bool {
        matches!(self, Story::FoundersCampus | Story::AfterglowMile | Story::EmpireDistrict | Story::NeoTokyoHeights | Story::Promenade)
    }

    /// [r4-leisure] The nightlife stories: commercial land on auto there
    /// leans to the leisure sub-zone.
    pub fn is_nightlife(self) -> bool {
        self.def().factors.nightlife
    }

    /// Number of stories.
    pub const COUNT: usize = 12;

    pub const ALL: [Story; Story::COUNT] = [
        Story::Capsule,
        Story::EcoVillage,
        Story::WalledQuarter,
        Story::AfterglowMile,
        Story::FoundersCampus,
        Story::OldTownCharter,
        Story::QuietAcres,
        Story::Promenade,
        Story::EmpireDistrict,
        Story::LanternLanes,
        Story::Shantytown,
        Story::NeoTokyoHeights,
    ];

    pub fn label(self) -> &'static str {
        self.def().name
    }

    pub fn key(self) -> &'static str {
        self.def().key
    }

    /// By key or label, case-insensitive ("Eco Village", "eco_village").
    pub fn parse(s: &str) -> Option<Story> {
        let s = s.trim().to_ascii_lowercase();
        let k = s.replace([' ', '-'], "_").replace('\'', "");
        // [r25-stories] Foundry Row became the Empire District.
        if k == "foundry_row" || k == "foundryrow" {
            return Some(Story::EmpireDistrict);
        }
        Story::ALL.into_iter().find(|x| x.key() == k || x.label().to_ascii_lowercase() == s || x.key().trim_start_matches("the_") == k.trim_start_matches("the_"))
    }

    /// The short backstory shown in the picker.
    pub fn backstory(self) -> &'static str {
        self.def().pitch
    }

    /// The name of the story's architecture.
    pub fn planned_look(self) -> &'static str {
        self.def().look_name
    }

    /// What the story sets, from its row in the story table
    /// (`story_defs.rs`, the one place a story is defined).
    pub fn preset(self) -> Preset {
        let d = self.def();
        Preset { residential: d.residential, commercial: d.commercial, industry: d.industry, historic: d.historic, height_limit: d.height_limit, policies: d.policies }
    }

    /// [malls] How readily strip malls and malls go up in the district,
    /// against a district with no story (1): the suburb's shopping parades
    /// and the neon strip's malls most, the night market's stalls and the
    /// walled quarter's alleys least, none behind the old town's charter.
    pub fn mall_bias(self) -> f32 {
        self.def().factors.mall_bias
    }

    /// What the story sets, in words, for the picker.
    pub fn sets(self) -> String {
        let p = self.preset();
        let mut v = vec![
            format!("homes: {}", p.residential.map_or("any", |r| r.label())),
            format!("shops: {}", p.commercial.map_or("any", |c| c.label())),
            // [r25-empireind] A story's industry policy, when it bars some.
            match self.def().factors.industry {
                crate::story_defs::IndustryPolicy::All => format!("industry: {}", p.industry.map_or("by the ground", |i| i.label())),
                pol => format!("industry: {}", pol.label()),
            },
        ];
        if p.historic {
            v.push("Historic freeze".into());
        }
        v.push(match p.height_limit {
            Some(m) => format!("height limit {m:.0} m"),
            None => "no height limit".into(),
        });
        format!("{}; {}", v.join(", "), p.policies.summary())
    }

    /// [r25-stories] What taking this story as the city story does to the
    /// whole city that the player is told before starting (the New Game
    /// screen, the District tool): its height limit (no towers anywhere),
    /// no new industry, no malls. The city story spreads only its looks,
    /// height limit, policies and these factors: a Historic freeze and an
    /// industry sub-zone hold only in districts the player paints.
    pub fn city_cautions(self) -> Vec<String> {
        let d = self.def();
        let mut v = Vec::new();
        if let Some(m) = d.height_limit {
            v.push(format!("{}'s {m:.0} m height limit holds over the whole city: no towers.", d.name));
        }
        if d.factors.industry != crate::story_defs::IndustryPolicy::All {
            v.push(format!("{}: {} anywhere in the city. Paint a district with another story for refineries, mines, smelters and farms.", d.name, d.factors.industry.label()));
        }
        if d.factors.mall_bias <= 0.0 {
            v.push(format!("{} builds no malls.", d.name));
        }
        v
    }

    /// [r25-stories] A story Random may pick for a whole city: one with
    /// nothing to warn about (no height limit, builds industry and malls).
    pub fn suits_random_city(self) -> bool {
        self.city_cautions().is_empty()
    }

    /// [r25-stories] The stories Random picks from for a new city.
    pub fn random_pool() -> Vec<Story> {
        Story::ALL.into_iter().filter(|s| s.suits_random_city()).collect()
    }

    /// Whether `d`'s building-type dials are exactly this story's.
    pub fn fits(self, d: &District) -> bool {
        let p = self.preset();
        p.residential == d.residential && p.commercial == d.commercial && p.industry == d.industry && p.historic == d.historic
    }

    /// The story an old district's dials are, if any: the one whose
    /// architecture is exactly the district's (its height limit aside), or
    /// was before the story got its own look ([`Story::fitted_before`]).
    /// A district with no dials, or dials no story has, has none.
    pub fn matching(d: &District) -> Option<Story> {
        if d.residential.is_none() && d.commercial.is_none() && d.industry.is_none() && !d.historic {
            return None;
        }
        Story::ALL.into_iter().find(|s| s.fits(d)).or_else(|| Story::ALL.into_iter().find(|s| s.fitted_before(d)))
    }

    /// [garden] Whether `d`'s dials are the architecture this story had
    /// before its own look (Quiet Acres: Suburban homes, shops as they
    /// come), so a save from then still finds its story.
    pub fn fitted_before(self, d: &District) -> bool {
        // [r25-stories] The dials the story had before its own look, from
        // the table (historic was never one of them).
        !d.historic && self.def().old_dials.iter().any(|o| o.residential == d.residential && o.commercial == d.commercial && o.industry == d.industry)
    }

    /// The story nearest a custom district's dials, to suggest: most dials
    /// in common, fewest at odds (`None` with no dials in common).
    pub fn closest(d: &District) -> Option<Story> {
        let score = |s: Story| {
            let p = s.preset();
            let mut n = 0i32;
            let mut cmp = |a: bool, b: bool, same: bool| {
                if a && b {
                    n += if same { 3 } else { -2 };
                } else if a || b {
                    n -= 1;
                }
            };
            cmp(p.residential.is_some(), d.residential.is_some(), p.residential == d.residential);
            cmp(p.commercial.is_some(), d.commercial.is_some(), p.commercial == d.commercial);
            cmp(p.industry.is_some(), d.industry.is_some(), p.industry == d.industry);
            cmp(p.historic, d.historic, true);
            n
        };
        let best = Story::ALL.into_iter().max_by_key(|s| (score(*s), -(s.index() as i32)))?;
        (score(best) > 0).then_some(best)
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zoning::LandUse;

    /// [stories] Every story sets something and no two set the same
    /// architecture (so an old district's dials match at most one), keys
    /// and labels parse back, and every preset's policies are in range.
    #[test]
    fn stories_are_distinct_and_parse() {
        for (i, a) in Story::ALL.iter().enumerate() {
            let p = a.preset();
            assert!(p.residential.is_some() || p.commercial.is_some() || p.industry.is_some() || p.historic, "{a:?} sets a building type");
            assert_eq!(p.policies, p.policies.clamped(), "{a:?} policies in range");
            assert!(!a.backstory().is_empty() && !a.sets().is_empty());
            assert_eq!(Story::parse(a.key()), Some(*a));
            assert_eq!(Story::parse(a.label()), Some(*a));
            for b in &Story::ALL[i + 1..] {
                let q = b.preset();
                assert!((p.residential, p.commercial, p.industry, p.historic) != (q.residential, q.commercial, q.industry, q.historic), "{a:?} and {b:?} build alike");
            }
        }
        assert_eq!(Story::parse("Founders Campus"), Some(Story::FoundersCampus));
        assert_eq!(Story::parse("walled quarter"), Some(Story::WalledQuarter));
    }

    /// [stories] Levies put builders off and support draws them, within bounds.
    #[test]
    fn policies_pull_growth_and_clamp() {
        let mut p = Policies::default();
        assert_eq!(p.pull(LandUse::Residential), 1.0);
        p.set(Policy::RentSupport, 0.9);
        assert_eq!(p.rent_support, MAX_RENT_SUPPORT, "clamped");
        assert!(p.pull(LandUse::Residential) > 1.4);
        p.set(Policy::BusinessRate, -1.0);
        assert_eq!(p.business_rate, MIN_BUSINESS_RATE);
        assert!(p.pull(LandUse::Commercial) > 1.0);
        p.set(Policy::BusinessRate, 0.1);
        assert!(p.pull(LandUse::Commercial) < 1.0);
        p.set(Policy::PollutionLevy, 0.2);
        assert_eq!(p.pull(LandUse::Industrial), 0.5);
        p.set(Policy::LateHours, 1.0);
        assert!(p.late_hours && p.pull(LandUse::Entertainment) > 1.0);
        assert!(p.summary().contains("late licence on"));
        assert_eq!(Policy::parse("bed_levy"), Some(Policy::BedLevy));
    }
}
