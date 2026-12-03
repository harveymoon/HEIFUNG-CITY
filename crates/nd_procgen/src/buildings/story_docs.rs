//! [r25-stories] The "Facts" block of each story's design doc
//! (`docs/districts/<key>.md`), written from the story table
//! (`nd_sim::story_defs`) and the looks' menus here, and the doc guard that
//! keeps the docs in step with the code (as the REMOTE.md and catalogue
//! guards do): `ND_BLESS_DOCS=1 cargo test -p nd_procgen story_docs` rewrites
//! the blocks.

use super::district::{look_mansion, look_styles, story_styles};
use super::Style;
use nd_sim::districts::District;
use nd_sim::stories::{Policy, Story};
use nd_sim::story_defs::{Clutter, Gate, LampModel, Wires};
use nd_sim::{LandUse, Tier};

pub const FACTS_START: &str = "<!-- doc-guard: story facts start (written from crates/nd_sim/src/story_defs.rs) -->\n";
pub const FACTS_END: &str = "<!-- doc-guard: story facts end -->";

/// The styles a story builds for a land use, every tier, most used first
/// (its own menu over its look's).
pub fn story_builds(story: Story, lu: LandUse) -> Vec<Style> {
    let mut d = District::new(1, String::new(), 0, 0);
    d.apply_story(Some(story));
    let mut weights: Vec<(Style, f32)> = Vec::new();
    for tier in Tier::ALL {
        let menu = story_styles(story, lu, tier).or_else(|| d.look_for(lu).and_then(|l| look_styles(l, lu, tier)));
        for (s, w) in menu.unwrap_or(&[]) {
            match weights.iter_mut().find(|(x, _)| x == s) {
                Some(e) => e.1 += w,
                None => weights.push((*s, *w)),
            }
        }
    }
    weights.sort_by(|a, b| b.1.total_cmp(&a.1).then((a.0 as usize).cmp(&(b.0 as usize))));
    weights.into_iter().map(|(s, _)| s).collect()
}

fn labels(v: &[Style]) -> String {
    if v.is_empty() {
        return "as anywhere in the city".into();
    }
    v.iter().map(|s| s.label()).collect::<Vec<_>>().join(", ")
}

/// The Facts block of a story's doc, markers excluded.
pub fn story_facts(story: Story) -> String {
    let d = story.def();
    let mut s = String::new();
    s += "## Facts (from the story table)\n\n";
    s += &format!("- **Key:** `{}`\n", d.key);
    s += &format!("- **Pitch (in game):** {}\n", d.pitch);
    s += &format!("- **Architecture:** {}\n", d.look_name);
    s += &format!("- **Homes look:** {}\n", d.residential.map_or("none of its own (homes as anywhere)", |r| r.label()));
    s += &format!("- **Shops look:** {}\n", d.commercial.map_or("none of its own (shops as anywhere)", |c| c.label()));
    s += &format!("- **Industry sub-zone:** {}\n", d.industry.map_or("none (industry by the ground)", |i| i.label()));
    // [r25-empireind] The story's industry policy.
    s += &format!("- **Industry allowed:** {}\n", d.factors.industry.label());
    s += &format!("- **Historic freeze:** {}\n", if d.historic { "yes" } else { "no" });
    s += &format!("- **Height limit:** {}\n", d.height_limit.map_or("none".to_string(), |m| format!("{m:.0} m")));
    let pols: Vec<String> = Policy::ALL.iter().filter(|p| d.policies.get(**p) != 0.0).map(|p| format!("{} {}", p.label(), d.policies.value_label(*p))).collect();
    s += &format!("- **Policies to start with:** {}\n", if pols.is_empty() { "none".to_string() } else { pols.join(", ") });
    s += &format!("- **Air rights:** {}\n", if d.policies.air_rights { "on (a supertall must buy its neighbours' air rights)" } else { "off" });
    s += "- **Builds:**\n";
    for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial] {
        s += &format!("  - {}: {}\n", lu_label(lu), labels(&story_builds(story, lu)));
    }
    let mut dist = District::new(1, String::new(), 0, 0);
    dist.apply_story(Some(story));
    if let Some(m) = dist.look_for(LandUse::Residential).and_then(look_mansion) {
        s += &format!("  - big houses: {}\n", m.label());
    }
    s += &format!("- **Skyline:** {}\n", match d.skyline {
        nd_sim::story_defs::Skyline::Supertalls(three) => format!("supertalls of its own: {}", three.iter().map(|t| t.label()).collect::<Vec<_>>().join(", ")),
        nd_sim::story_defs::Skyline::Landmark { label, .. } => format!("no supertalls (its height limit); its landmark is {label}"),
    });
    s += &format!("- **Street kit:** {}\n", kit_words(story));
    let n = &d.night;
    let mut night = Vec::new();
    if n.own_light {
        night.push("windows keep the look's own colours".to_string());
    }
    if n.signs.is_some() {
        night.push("its own sign colours".into());
    }
    if n.windows.is_some() {
        night.push("its own window colours".into());
    }
    if n.awnings.is_some() {
        night.push("its own awnings".into());
    }
    s += &format!("- **Night:** {}\n", if night.is_empty() { "the city's room-by-room lamps".to_string() } else { night.join(", ") });
    let f = &d.factors;
    s += &format!("- **Malls:** {:.1} x as readily as with no story\n", f.mall_bias);
    s += &format!("- **Nightlife lean:** {}\n", if f.nightlife { "yes (commercial land leans to leisure)" } else { "no" });
    s += &format!("- **Self-built homes (the Stacks may stand on any block):** {}\n", if f.self_built { "yes" } else { "no" });
    s
}

fn lu_label(lu: LandUse) -> &'static str {
    match lu {
        LandUse::Residential => "homes",
        LandUse::Commercial => "shops and offices",
        LandUse::Entertainment => "nights out",
        LandUse::Industrial => "industry",
        _ => "other",
    }
}

fn kit_words(story: Story) -> String {
    let Some(k) = &story.def().street_kit else { return "none yet (the plain street)".into() };
    let lamps: Vec<&str> = k
        .lamp
        .models
        .iter()
        .map(|(m, _)| match m {
            LampModel::Cobra => "cobra-head sodium",
            LampModel::Tube => "bare tube",
            LampModel::Lanterns => "twin lantern",
        })
        .collect();
    let wires = match k.wires {
        Wires::None => "no wires",
        Wires::Festoons => "festoons across the street",
        Wires::Tangle => "a tangle of overhead cables",
    };
    let clutter = match k.clutter {
        Clutter::None => "no clutter",
        Clutter::Alley => "alley clutter",
        Clutter::Strip => "lit sign boards and vending machines",
        Clutter::Grid => "hydrants, newspaper boxes, rubbish bags, steam stacks and yellow cabs at the kerb",
    };
    let gate = match k.gate {
        None => "no gate",
        Some(Gate::Walled) => "a walled gate",
        Some(Gate::Neon) => "a neon arch",
    };
    format!("{} lamps {:.0}-{:.0} m apart ({:.0}% dead), {wires}, {clutter}, {gate}{}", lamps.join(" and "), k.lamp.spacing.0, k.lamp.spacing.1, k.lamp.dead * 100.0, if k.worn { ", worn wet ground" } else { "" })
}

/// The index of the story docs (`docs/districts/README.md`'s block).
pub fn story_index() -> String {
    let mut s = String::from("| Story | Key | Architecture | Height limit | Doc |\n|---|---|---|---|---|\n");
    for st in Story::ALL {
        let d = st.def();
        s += &format!("| {} | `{}` | {} | {} | [{}.md]({}.md) |\n", d.name, d.key, d.look_name, d.height_limit.map_or("none".to_string(), |m| format!("{m:.0} m")), d.key, d.key);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docs() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/districts")
    }

    /// Check (or with `ND_BLESS_DOCS` rewrite) the block between the markers.
    fn guard(path: &std::path::Path, want: &str) -> Option<String> {
        let doc = std::fs::read_to_string(path).unwrap_or_else(|_| panic!("{} is missing", path.display())).replace("\r\n", "\n");
        let a = doc.find(FACTS_START).unwrap_or_else(|| panic!("{} has no doc-guard start marker", path.display())) + FACTS_START.len();
        let b = a + doc[a..].find(FACTS_END).unwrap_or_else(|| panic!("{} has no doc-guard end marker", path.display()));
        if doc[a..b] == *want {
            return None;
        }
        if std::env::var_os("ND_BLESS_DOCS").is_some() {
            std::fs::write(path, format!("{}{}{}", &doc[..a], want, &doc[b..])).expect("write");
            return None;
        }
        Some(format!("{}'s facts are out of date; run with ND_BLESS_DOCS=1 to rewrite them. Wanted:\n{want}", path.display()))
    }

    /// [r25-stories] Every story has its design doc, and its Facts block is
    /// what the story table says; the index lists every story.
    #[test]
    fn story_docs_match_the_table() {
        let mut bad = Vec::new();
        for st in Story::ALL {
            let path = docs().join(format!("{}.md", st.def().key));
            let doc = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("docs/districts/{}.md is missing", st.def().key));
            assert!(doc.starts_with(&format!("# {}", st.def().name)), "{} starts with its name", path.display());
            bad.extend(guard(&path, &format!("{}{FACTS_END_LINE}", story_facts(st))));
        }
        bad.extend(guard(&docs().join("README.md"), &format!("{}{FACTS_END_LINE}", story_index())));
        assert!(bad.is_empty(), "{}", bad.join("\n\n"));
    }

    /// The block ends on a blank line before the end marker.
    const FACTS_END_LINE: &str = "\n";

    #[test]
    fn every_story_builds_something() {
        for st in Story::ALL {
            let any = [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial].iter().any(|lu| !story_builds(st, *lu).is_empty());
            assert!(any, "{st:?}");
        }
    }
}
