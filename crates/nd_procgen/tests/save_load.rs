//! [r44-tidy] A save and a load change nothing: a city run for a day, saved
//! and loaded, holds what it held.

use nd_minds::{HybridMind, MockBackend};
use nd_procgen::buildings::{adjacency::StyleBook, BuildingRules};
use nd_sim::World;
use std::collections::{BTreeMap, HashMap};

/// One value of a save's RON: its name (a field, a map's key, nothing in a
/// list) and where it and what is nested in it stand.
struct Item<'a> {
    name: &'a str,
    text: &'a str,
    /// A plain value whole, or up to the bracket of one with values in it.
    head: &'a str,
    /// The index past its last nested item.
    end: usize,
}

/// A save's RON as a list of values, each followed by those nested in it.
fn items(ron: &str) -> Vec<Item<'_>> {
    let mut out = Vec::new();
    value(ron, space(ron, 0), "", &mut out);
    out
}

fn space(ron: &str, at: usize) -> usize {
    ron[at..].find(|c: char| !c.is_whitespace()).map_or(ron.len(), |n| at + n)
}

/// Read the value at `at` into `out`; returns where it ends.
fn value<'a>(ron: &'a str, at: usize, name: &'a str, out: &mut Vec<Item<'a>>) -> usize {
    let bytes = ron.as_bytes();
    let me = out.len();
    out.push(Item { name, text: "", head: "", end: 0 });
    let mut i = at;
    while i < bytes.len() && !b",:)]}([{".contains(&bytes[i]) {
        if let q @ (b'"' | b'\'') = bytes[i] {
            i += 1;
            while bytes[i] != q {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
        }
        i += 1;
    }
    let mut head = i;
    if i < bytes.len() && b"([{".contains(&bytes[i]) {
        head = i + 1;
        i = space(ron, head);
        while !b")]}".contains(&bytes[i]) {
            let child = out.len();
            let mut to = value(ron, i, "", out);
            if bytes[to] == b':' {
                // That was the name.
                out.truncate(child);
                to = value(ron, space(ron, to + 1), ron[i..to].trim(), out);
            }
            i = space(ron, to);
            if bytes[i] == b',' {
                i = space(ron, i + 1);
            }
        }
        i += 1;
    }
    out[me].text = ron[at..i].trim_end();
    out[me].head = ron[at..head].trim_end();
    out[me].end = out.len();
    i
}

/// Every place two saves differ: the field (list places and keys as `*`),
/// how often, and the first few.
type Found = BTreeMap<String, (usize, Vec<String>)>;

struct Saves<'a> {
    a: Vec<Item<'a>>,
    b: Vec<Item<'a>>,
    found: Found,
}

impl<'a> Saves<'a> {
    fn note(&mut self, path: &str, at: &str, a: &str, b: &str) {
        let short = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect::<String>();
        let e = self.found.entry(path.to_string()).or_default();
        e.0 += 1;
        if e.1.len() < 4 {
            e.1.push(format!("{at}: {} -> {}", short(a), short(b)));
        }
    }

    fn nested(v: &[Item], i: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut k = i + 1;
        while k < v[i].end {
            out.push(k);
            k = v[k].end;
        }
        out
    }

    fn compare(&mut self, i: usize, j: usize, path: &str, at: &str) {
        let (x, y) = (&self.a[i], &self.b[j]);
        if x.text == y.text {
            return;
        }
        let (xt, yt) = (x.text, y.text);
        let (xs, ys) = (Self::nested(&self.a, i), Self::nested(&self.b, j));
        if x.head != y.head || (xs.is_empty() && ys.is_empty()) {
            self.note(path, at, xt, yt);
            return;
        }
        let named = xs.iter().map(|&k| self.a[k].name).chain(ys.iter().map(|&k| self.b[k].name)).all(|n| !n.is_empty());
        if named {
            let mut left: HashMap<&str, usize> = ys.iter().map(|&k| (self.b[k].name, k)).collect();
            for k in xs {
                let n = self.a[k].name;
                let word = n.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                let sub = format!("{path}.{}", if word { n } else { "*" });
                match left.remove(n) {
                    Some(m) => self.compare(k, m, &sub, &format!("{at}.{n}")),
                    None => {
                        let t = self.a[k].text;
                        self.note(&sub, &format!("{at}.{n}"), t, "(gone)")
                    }
                }
            }
            for (n, m) in left {
                let t = self.b[m].text;
                self.note(&format!("{path}.*"), &format!("{at}.{n}"), "(none)", t);
            }
        } else {
            for (n, k) in xs.iter().enumerate() {
                match ys.get(n) {
                    Some(&m) => self.compare(*k, m, &format!("{path}.*"), &format!("{at}.{n}")),
                    None => {
                        let t = self.a[*k].text;
                        self.note(&format!("{path}.*"), &format!("{at}.{n}"), t, "(gone)")
                    }
                }
            }
            for (n, &m) in ys.iter().enumerate().skip(xs.len()) {
                let t = self.b[m].text;
                self.note(&format!("{path}.*"), &format!("{at}.{n}"), "(none)", t);
            }
        }
    }
}

fn differences(a: &str, b: &str) -> Found {
    let mut s = Saves { a: items(a), b: items(b), found: Found::new() };
    s.compare(0, 0, "", "");
    s.found
}

/// The compare itself: a list of pairs, a map with keys of several lines, a
/// nested field, something gone.
#[test]
fn the_compare_names_every_field_that_differs() {
    let a = "(\n    pairs: [\n        ((\n            idx: 1,\n        ), (\n            2,\n        )),\n    ],\n    shops: {\n        (\n            idx: 7,\n        ): (\n            rent: 10,\n            sign: \"A: (b\",\n        ),\n    },\n    money: 5,\n)\n";
    assert!(differences(a, a).is_empty());
    let found = |b: &str| differences(a, b).into_keys().collect::<Vec<_>>();
    assert_eq!(found(&a.replace("money: 5", "money: 6")), [".money"]);
    assert_eq!(found(&a.replace("rent: 10", "rent: 11")), [".shops.*.rent"]);
    assert_eq!(found(&a.replace("            2,\n", "            3,\n")), [".pairs.*.*.*"]);
    assert_eq!(found(&a.replace("            sign: \"A: (b\",\n", "")), [".shops.*.sign"]);
    assert_eq!(found(&a.replace("idx: 7", "idx: 8")), [".shops.*"], "one shop for another");
    let b = "(two: ((n: 1, c: '\\''), (n: 2, c: ')')), day: [], some: Some((\"\\\"(\", 3)))";
    assert!(differences(b, b).is_empty());
    let found = |to: &str| differences(b, to).into_keys().collect::<Vec<_>>();
    assert_eq!(found(&b.replace("n: 2", "n: 3")), [".two.*.n"]);
    assert_eq!(found(&b.replace("day: []", "day: [(1), (2)]")), [".day.*"]);
    assert_eq!(found(&b.replace("3)", "4)")), [".some.*.*"]);
}

/// What a load works out again on purpose (its place in the save), and why.
const WORKED_OUT: &[(&str, &str)] = &[
    (".plan_version", "the app's plan caches start afresh"),
    (".foot_wear.version", "the app draws the ground of a loaded city anew"),
    (".economy.bank.fixed.0.units", "the outside world, the other side of every balance in town: opened as what makes the accounts add up to nothing"),
];

/// What differs in `w` after a save and a load, one line for each field, and
/// the buildings that would be drawn as another kind.
fn after_a_load(w: &World, book: &mut StyleBook) -> Vec<String> {
    let rules = BuildingRules::default();
    book.refresh(w, &rules);
    let text = w.to_ron().unwrap();
    let back = World::from_ron(&text).unwrap();
    let mut out: Vec<String> = differences(&text, &back.to_ron().unwrap())
        .into_iter()
        .filter(|(_, (n, at))| *n > at.len() || at.iter().any(|a| !WORKED_OUT.iter().any(|(p, _)| a.split(": ").next() == Some(*p))))
        .map(|(path, (n, at))| format!("{path}: {n}\n      {}", at.join("\n      ")))
        .collect();
    let mut fresh = StyleBook::default();
    fresh.refresh(&back, &rules);
    for (id, b) in w.buildings.iter() {
        if fresh.style(id) != book.style(id) {
            out.push(format!("{id:?} on {:?} is drawn as {:?}, was {:?}", b.lot, fresh.style(id), book.style(id)));
        }
    }
    out
}

/// Play `hours` on, the styles picked every hour as the app does.
fn play(w: &mut World, minds: &mut HybridMind, book: &mut StyleBook, hours: u64) {
    let rules = BuildingRules::default();
    for _ in 0..hours {
        for _ in 0..60 {
            w.tick(minds);
        }
        w.drain_events();
        book.refresh(w, &rules);
    }
}

/// The demo district with a metro line through it, at every hour of its
/// second day: people, shops, homes, money, cars, buses and trains.
#[test]
fn a_town_comes_back_from_a_save_as_it_was() {
    let mut w = World::new(nd_sim::WorldConfig::default());
    nd_sim::scenarios::demo_district(&mut w);
    let (mut minds, mut book) = (HybridMind::new(Box::new(MockBackend::default())), StyleBook::default());
    let plots: Vec<_> = w.lots.iter().filter(|(_, l)| l.building.is_none() && l.car_access()).map(|(id, l)| (id, l.center)).collect();
    let far = |a: nd_sim::Vec2| plots.iter().max_by(|x, y| x.1.distance(a).total_cmp(&y.1.distance(a))).unwrap();
    let one = far(plots[0].1);
    let two = far(one.1);
    w.grant_treasury(5_000_000.0);
    let stations = [one.0, two.0].map(|l| w.build_metro_station(l).expect("a metro station"));
    w.add_metro_line(&stations).expect("a metro line");
    play(&mut w, &mut minds, &mut book, 24);
    let (mut trains, mut metro, mut cars) = (0, 0, 0);
    for hour in 0..24 {
        play(&mut w, &mut minds, &mut book, 1);
        trains += w.rail.trains.len();
        metro += w.subway.trains.len();
        cars += w.traffic.cars.len();
        let found = after_a_load(&w, &mut book);
        assert!(found.is_empty(), "saved at hour {hour} of day 2, {} fields differ:\n{}", found.len(), found.join("\n"));
    }
    assert!(w.citizens.len() > 20 && trains > 0 && metro > 0 && cars > 0, "nothing to compare: {} people, {trains} trains, {metro} metro trains, {cars} cars", w.citizens.len());
}

/// The same on real cities: `ND_SAVES=folder/a.ron,folder/b.ron`, at every
/// hour of the next `ND_HOURS` (24).
#[test]
#[ignore = "needs a folder of saves"]
fn saves_of_real_cities() {
    let list = std::env::var("ND_SAVES").expect("ND_SAVES=folder/a.ron,folder/b.ron");
    let hours: u64 = std::env::var("ND_HOURS").ok().and_then(|h| h.parse().ok()).unwrap_or(24);
    let mut bad = 0;
    for path in list.split(',') {
        let mut w = World::read_save(path).unwrap();
        let (mut minds, mut book) = (HybridMind::new(Box::new(MockBackend::default())), StyleBook::default());
        let mut found = 0;
        for hour in 1..=hours {
            play(&mut w, &mut minds, &mut book, 1);
            let now = after_a_load(&w, &mut book);
            now.iter().for_each(|f| println!("  {path} {hour} h on: {f}"));
            found += now.len();
        }
        println!(
            "{path}, {hours} h on: {} buildings, {} shops let, {} lots, {} people, {} households, {} cars, {} trains, {} metro trains, treasury {:.0}: {} fields differ",
            w.buildings.len(), w.buildings.values().map(|b| b.units.len()).sum::<usize>(), w.lots.len(), w.citizens.len(), w.households.len(), w.traffic.cars.len(), w.rail.trains.len(), w.subway.trains.len(), w.economy.treasury, found
        );
        bad += found;
    }
    assert_eq!(bad, 0, "a save and a load changed something");
}
