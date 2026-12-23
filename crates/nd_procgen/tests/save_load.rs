//! [r44-tidy] A save and a load change nothing: a city run for a day, saved
//! and loaded, holds what it held.

use nd_minds::{HybridMind, MockBackend};
use nd_procgen::buildings::{adjacency::StyleBook, BuildingRules};
use nd_sim::World;
use std::collections::{BTreeMap, HashMap};

/// One item of a save's RON: its name (a field, a map's key, nothing in a
/// list) and where it and what is nested in it stand.
struct Item<'a> {
    name: &'a str,
    text: &'a str,
    /// Its own first line, after the name.
    head: &'a str,
    /// The index past its last nested item.
    end: usize,
}

/// A save's RON (one item a line, as `World::to_ron` writes it) as a list of
/// items, each followed by those nested in it.
fn items(ron: &str) -> Vec<Item<'_>> {
    let mut out: Vec<Item> = Vec::new();
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut at = 0;
    for line in ron.split_inclusive('\n') {
        let from = at;
        at += line.len();
        let t = line.trim();
        let opens = t.ends_with(['(', '[', '{']);
        let mut from_key = None;
        if t.starts_with([')', ']', '}']) {
            if let Some((i, start)) = open.pop() {
                out[i].text = &ron[start..at];
                out[i].end = out.len();
                // A key of several lines ends here: `): value`.
                if t.contains("): ") {
                    from_key = Some(ron[start..from].trim());
                    out.truncate(i);
                }
            }
            // (`), (` closes one of a list and opens the next.)
            if from_key.is_none() && !opens {
                continue;
            }
        }
        let (name, head) = match (from_key, name_end(t)) {
            (Some(k), _) => (k, t),
            (None, Some(i)) => (&t[..i], t[i + 1..].trim()),
            _ => ("", t),
        };
        out.push(Item { name, text: line, head, end: out.len() + 1 });
        if opens {
            open.push((out.len() - 1, from));
        }
    }
    out
}

/// Where the name of `name: value` ends (a map's key may hold brackets and
/// strings of its own).
fn name_end(t: &str) -> Option<usize> {
    let (mut deep, mut quoted) = (0, false);
    for (i, c) in t.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' | '[' | '{' if !quoted => deep += 1,
            ')' | ']' | '}' if !quoted => deep -= 1,
            ':' if !quoted && deep == 0 => return Some(i),
            _ => {}
        }
    }
    None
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
        if x.head.trim_end_matches(',') != y.head.trim_end_matches(',') || xs.is_empty() || ys.is_empty() {
            if x.head.trim_end_matches(',') != y.head.trim_end_matches(',') || xs.len() != ys.len() {
                self.note(path, at, xt, yt);
            }
            return;
        }
        let named = xs.iter().all(|&k| !self.a[k].name.is_empty());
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
    assert_eq!(found(&a.replace("            2,\n", "            3,\n")).len(), 1);
    assert_eq!(found(&a.replace("            sign: \"A: (b\",\n", "")).len(), 1);
}

/// What a load works out again on purpose, and why.
const WORKED_OUT: &[(&str, &str)] = &[
    (".plan_version", "the app's plan caches start afresh"),
    (".economy.bank.fixed.units", "the other side of every balance in town: opened as what makes the accounts add up to nothing"),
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
        .filter(|(path, _)| !WORKED_OUT.iter().any(|(p, _)| p == path))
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

/// The same on real cities: `ND_SAVES=folder/a.ron,folder/b.ron`, played on
/// for `ND_HOURS` (24) first.
#[test]
#[ignore = "needs a folder of saves"]
fn saves_of_real_cities() {
    let list = std::env::var("ND_SAVES").expect("ND_SAVES=folder/a.ron,folder/b.ron");
    let hours: u64 = std::env::var("ND_HOURS").ok().and_then(|h| h.parse().ok()).unwrap_or(24);
    let mut bad = 0;
    for path in list.split(',') {
        let mut w = World::read_save(path).unwrap();
        let (mut minds, mut book) = (HybridMind::new(Box::new(MockBackend::default())), StyleBook::default());
        play(&mut w, &mut minds, &mut book, hours);
        let found = after_a_load(&w, &mut book);
        println!(
            "{path}, {hours} h on: {} buildings, {} shops let, {} lots, {} people, {} households, {} cars, {} trains, {} metro trains, treasury {:.0}: {} fields differ",
            w.buildings.len(), w.buildings.values().map(|b| b.units.len()).sum::<usize>(), w.lots.len(), w.citizens.len(), w.households.len(), w.traffic.cars.len(), w.rail.trains.len(), w.subway.trains.len(), w.economy.treasury, found.len()
        );
        found.iter().for_each(|f| println!("  {f}"));
        bad += found.len();
    }
    assert_eq!(bad, 0, "a save and a load changed something");
}
