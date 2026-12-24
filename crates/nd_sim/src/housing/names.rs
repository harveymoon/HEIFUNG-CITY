//! [r46-estates] What estates are called: invented, in the way of their
//! district, never a real estate's name. Hong Kong's developers like luck,
//! numbers and gardens; the lanes' housing offices name a new village after
//! what stood there; a luxury tower takes a foreign word; an American
//! subdivision is named after what it was built over.

use super::BlockPlan;
use crate::districts::Look;
use crate::hash::mix;

const LUCK: &[&str] = &["Ninefold", "Twice-Lucky", "Thirteen", "Copper", "Borrowed", "Paper", "Second", "Lacquer", "Tin", "Long-Awaited", "Vermilion", "Humble", "Eighty-Eight", "Clockwork"];
const THING: &[&str] = &["Carp", "Kiln", "Umbrella", "Persimmon", "Abacus", "Heron", "Kettle", "Magpie", "Ladder", "Teapot", "Lychee", "Cormorant", "Sampan", "Bell"];
const COURT: &[&str] = &["Court", "Gardens", "Estate", "Terrace", "Mansions", "Villas"];

const LANE: &[&str] = &["Ropewalk", "Noodle Press", "Old Ferry Stage", "Broom Makers'", "Lamp Oil", "Duck Pond", "Salt Store", "Button Works", "Paper Kite", "Tea Chest", "Tin Whistle", "Stone Mill"];
const VILLAGE: &[&str] = &["New Village", "Rows", "Compound", "Workers' Village", "Lanes"];

const LUXE: &[&str] = &["Meridiane", "Aurelle", "Solenne", "Vantage", "Corvina", "Oriel", "Lumiere", "Halcyra", "Opaline", "Monarca", "Serafine", "Veridia"];
const LUXE_END: &[&str] = &["Residences", "Towers", "Heights", "on the Crescent", "Grand"];

const FIELD: &[&str] = &["Copper Finch", "Whistling Mill", "Foxglove", "Quail Hollow", "Tumbled Stone", "Old Orchard", "Lark Meadow", "Buckthorn", "Painted Barn", "Windfall", "Persimmon Creek", "Sleepy Heron"];
const TRACT: &[&str] = &["Acres", "Estates", "Run", "Commons", "Pointe", "Farms", "Crossing"];

const FLOWER: &[&str] = &["Hollyhock", "Thistledown", "Larkspur", "Honeysuckle", "Bramble", "Cowslip", "Lavender", "Primrose", "Elderflower", "Sweetbriar"];
const GREEN: &[&str] = &["Court", "Green", "Gardens", "Meadow", "Walk"];

/// The name of an estate of `plan` under `look`, from its own seed; `taken`
/// says which names the city has used.
pub fn name(plan: BlockPlan, look: Option<Look>, seed: u64, taken: impl Fn(&str) -> bool) -> String {
    let one = |h: u64| {
        let pick = |list: &[&'static str], salt: u64| list[(mix(h, salt) % list.len() as u64) as usize];
        match (plan, look) {
            (BlockPlan::House, Some(Look::Garden)) => format!("{} {}", pick(FLOWER, 1), pick(GREEN, 2)),
            (BlockPlan::House, _) => format!("{} {}", pick(FIELD, 3), pick(TRACT, 4)),
            (BlockPlan::Walkup, _) => format!("{} {}", pick(LANE, 5), pick(VILLAGE, 6)),
            (BlockPlan::Luxe, _) => format!("The {} {}", pick(LUXE, 7), pick(LUXE_END, 8)),
            _ => format!("{} {} {}", pick(LUCK, 9), pick(THING, 10), pick(COURT, 11)),
        }
    };
    let first = one(seed);
    (0..24).map(|k| one(mix(seed, k))).find(|n| !taken(n)).unwrap_or_else(|| (2..).map(|k| format!("{first} {k}")).find(|n| !taken(n)).unwrap_or(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_estate_never_takes_a_name_the_city_has_used() {
        let mut used: Vec<String> = Vec::new();
        for seed in 0..400u64 {
            for (plan, look) in [(BlockPlan::Tower, Look::Kowloon), (BlockPlan::Walkup, Look::Lantern), (BlockPlan::Luxe, Look::SkylineLuxe), (BlockPlan::House, Look::Suburban), (BlockPlan::House, Look::Garden)] {
                let n = name(plan, Some(look), seed, |n| used.iter().any(|u| u == n));
                assert!(!used.contains(&n), "{n}");
                assert_eq!(n.trim(), n);
                used.push(n);
            }
        }
    }
}
