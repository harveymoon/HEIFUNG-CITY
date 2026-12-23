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
            if from_key.is_none() {
                continue;
            }
        }
        let opens = t.ends_with(['(', '[', '{']);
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

fn after_a_load(name: &str, w: &World) -> usize {
    let rules = BuildingRules::default();
    let mut book = StyleBook::default();
    book.refresh(w, &rules);
    let text = w.to_ron().unwrap();
    let back = World::from_ron(&text).unwrap();
    let v = items(&text);
    for k in Saves::nested(&v, 0) {
        if v[k].name.is_empty() {
            println!("{name} UNNAMED {}", v[k].text.chars().take(300).collect::<String>());
        }
    }
    for (i, (a, b)) in w.traffic.net.lanes.iter().zip(&back.traffic.net.lanes).enumerate().filter(|(_, (a, b))| (a.length - b.length).abs() > 1e-6).take(12) {
        println!("{name} LANE {i} {:?} {} -> {}, {} points -> {}", a.kind, a.length, b.length, a.points.len(), b.points.len());
    }
    for (id, c) in w.traffic.cars.iter() {
        let l = &w.traffic.net.lanes[c.route[c.idx] as usize];
        if c.s > l.length {
            println!("{name} PAST {id:?} s {} of {} {:?} v {} s_end {} entering {} {:?} role {:?}", c.s, l.length, l.kind, c.v, c.s_end, c.entering, c.errand, c.role);
        }
    }
    for (id, b) in w.buildings.iter().filter(|(id, b)| back.buildings.get(*id).is_some_and(|x| x.mall_bays != b.mall_bays)) {
        println!("{name} MALL {id:?} {:?} {:?} construction {} demolition {} extra {}", b.name, b.plot.form, b.construction.is_some(), b.demolition.is_some(), b.plot.extra_lots.len());
    }
    let found = differences(&text, &back.to_ron().unwrap());
    for (path, (n, at)) in &found {
        println!("{name} {path}: {n}");
        for a in at {
            println!("      {a}");
        }
    }
    let mut fresh = StyleBook::default();
    fresh.refresh(&back, &rules);
    for (id, b) in w.buildings.iter() {
        if fresh.style(id) != book.style(id) {
            println!("{name} STYLE {id:?} {:?} {:?} form {:?}: {:?} -> {:?}", b.lot, b.business().map(|z| z.kind), b.plot.form, book.style(id), fresh.style(id));
        }
    }
    println!("{name} trains {} -> {}, metro {} -> {}", w.rail.trains.len(), back.rail.trains.len(), w.subway.trains.len(), back.subway.trains.len());
    found.len()
}

#[test]
#[ignore = "needs a folder of saves"]
fn saves_of_real_cities() {
    let dir = std::env::var("ND_SAVES").expect("ND_SAVES=folder/a.ron,folder/b.ron");
    let hours: u64 = std::env::var("ND_HOURS").ok().and_then(|h| h.parse().ok()).unwrap_or(24);
    for path in dir.split(',') {
        let name = path.rsplit('/').next().unwrap();
        let mut w = World::read_save(path).unwrap();
        let rules = BuildingRules::default();
        let mut minds = HybridMind::new(Box::new(MockBackend::default()));
        let mut book = StyleBook::default();
        for _ in 0..hours {
            for _ in 0..60 {
                w.tick(&mut minds);
            }
            w.drain_events();
            book.refresh(&w, &rules);
        }
        after_a_load(name, &w);
    }
}
