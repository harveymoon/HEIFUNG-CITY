//! [r21-speed] A save's RON parsed on several threads. Two thirds of a big
//! city's save is its citizens (107 of 161 MB on Harvey's day-82 city), and
//! one serde pass over all of it took ~2 s of the 3.6 s load. Here the text
//! is cut at its top-level fields first (a byte scan that knows strings and
//! brackets): the citizens' list goes to several threads in runs of whole
//! slots, a few other big fields to a thread each, and the rest of the world
//! is parsed on this thread with those fields left out (they are all
//! `#[serde(default)]`), then put back. The citizens' slot map is rebuilt
//! slot for slot as the serial parse builds it: the same versions, the same
//! free list (`slotmap_from_slots`), so the city goes on exactly the same.
//! Anything unexpected (a field missing, a piece that does not parse) gives
//! `None`, and the caller parses the whole text the plain way (its errors
//! are the ones a player sees).

use super::*;
use crate::par::survivable;
use serde::Deserialize;
use slotmap::Key;

/// A `SlotMap` slot as slotmap saves it.
#[derive(Deserialize)]
struct SlotMirror<T> {
    value: Option<T>,
    version: u32,
}

/// Saves smaller than this are parsed the plain way (threads cost more than
/// they save on a small town or a test's world).
const PARALLEL_MIN_BYTES: usize = 8 << 20;

/// The fields parsed on threads of their own, beside the citizens.
const SIDE_FIELDS: [&str; 7] = ["social", "insight", "households", "vehicles", "travel", "peds", "road_log"];

/// Past whitespace (and RON's line comments) from `i`.
fn skip_ws(b: &[u8], mut i: usize) -> usize {
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i + 1 < b.len() && b[i] == b'/' && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        return i;
    }
}

/// The end of the value starting at `i`: the index of the `,` or closing
/// bracket that ends it at its own depth. Strings (with escapes) and char
/// literals are stepped over whole. `None` for a raw string or block
/// comment (never written by the game's saves) or running off the end.
fn value_end(b: &[u8], mut i: usize) -> Option<usize> {
    let mut depth: i64 = 0;
    while i < b.len() {
        match b[i] {
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                if i >= b.len() {
                    return None;
                }
            }
            b'\'' => {
                // 'c' or '\n' or '\u{..}'
                i += 1;
                while i < b.len() && b[i] != b'\'' {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                if i >= b.len() {
                    return None;
                }
            }
            // A raw string (`r"..."`, `r#"..."#`) is not stepped over: the
            // plain parse takes it. `r#None` is a raw identifier (an enum
            // variant named like a keyword), stepped over as any word.
            b'r' if i + 1 < b.len() && matches!(b[i + 1], b'"' | b'#') && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_')) => {
                let mut k = i + 1;
                while k < b.len() && b[k] == b'#' {
                    k += 1;
                }
                if k < b.len() && b[k] == b'"' {
                    return None;
                }
            }
            b'/' if i + 1 < b.len() && b[i + 1] == b'*' => return None,
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            b',' if depth == 0 => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// A field of the top-level struct: its name, the span `name: value,` to
/// cut from the text, and the value's own text.
struct Field<'a> {
    name: &'a str,
    cut: (usize, usize),
    value: &'a str,
}

/// The top-level struct's fields, or `None` if the text is not one plain
/// `( name: value, ... )` (an extensions header, a struct name, junk after).
fn top_fields(text: &str) -> Option<Vec<Field<'_>>> {
    let b = text.as_bytes();
    let mut i = skip_ws(b, 0);
    if b.get(i) != Some(&b'(') {
        return None;
    }
    i += 1;
    let mut out = Vec::new();
    loop {
        i = skip_ws(b, i);
        match b.get(i)? {
            b')' => break,
            c if c.is_ascii_alphabetic() || *c == b'_' => {}
            _ => return None,
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        let name = &text[start..i];
        i = skip_ws(b, i);
        if b.get(i) != Some(&b':') {
            return None;
        }
        let v0 = skip_ws(b, i + 1);
        let v1 = value_end(b, v0)?;
        let value = text[v0..v1].trim_end();
        let end = if b[v1] == b',' { v1 + 1 } else { v1 };
        out.push(Field { name, cut: (start, end), value });
        i = end;
    }
    // Nothing after the struct but whitespace.
    (skip_ws(b, i + 1) == b.len()).then_some(out)
}

/// The elements of a `[ ... ]` list: each one's byte span in `text`
/// (relative to the list's own text).
fn list_items(list: &str) -> Option<Vec<(usize, usize)>> {
    let b = list.as_bytes();
    let mut i = skip_ws(b, 0);
    if b.get(i) != Some(&b'[') {
        return None;
    }
    i += 1;
    let mut out = Vec::new();
    loop {
        i = skip_ws(b, i);
        if *b.get(i)? == b']' {
            break;
        }
        let end = value_end(b, i)?;
        out.push((i, end));
        i = if b[end] == b',' { end + 1 } else { end };
    }
    (skip_ws(b, i + 1) == b.len()).then_some(out)
}

/// Parse a list of slot-map slots on up to `threads` threads, in runs of
/// whole slots, back in order.
fn parse_slots<T: for<'de> Deserialize<'de> + Send>(list: &str, threads: usize) -> Option<Vec<SlotMirror<T>>> {
    let items = list_items(list)?;
    if items.is_empty() {
        return Some(Vec::new());
    }
    let total = items.last()?.1 - items[0].0;
    let per = total / threads.max(1) + 1;
    // Runs of consecutive items of about `per` bytes each.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut first = 0;
    for k in 0..items.len() {
        if items[k].1 - items[first].0 >= per || k + 1 == items.len() {
            runs.push((first, k));
            first = k + 1;
        }
    }
    let parts: Vec<Option<Vec<SlotMirror<T>>>> = std::thread::scope(|s| {
        let handles: Vec<_> = runs
            .iter()
            .map(|&(a, z)| {
                let body = &list[items[a].0..items[z].1];
                s.spawn(survivable(move || {
                    let mut chunk = String::with_capacity(body.len() + 2);
                    chunk.push('[');
                    chunk.push_str(body);
                    chunk.push(']');
                    piece(ron::from_str::<Vec<SlotMirror<T>>>(&chunk), "a run of slots")
                }))
            })
            .collect();
        handles.into_iter().map(|h| h.join().ok().flatten()).collect()
    });
    let mut out = Vec::with_capacity(items.len());
    for p in parts {
        out.extend(p?);
    }
    (out.len() == items.len()).then_some(out)
}

/// A slot map exactly as slotmap's own `Deserialize` builds it from these
/// slots: every slot at its index with its version, occupied or vacant as
/// saved, the free list threaded through the vacant slots in the same order.
/// Built through the public API: each slot is pushed, then cycled (taken out
/// and put back, two versions a turn) up to its version, then the vacant ones
/// taken out in index order (slotmap's deserializer links each vacant slot to
/// the one before it, the last at the head). `None` where the slots are not
/// what slotmap accepts, or a vacant slot has no value to stand in.
fn slotmap_from_slots<K: Key, V: Clone>(slots: Vec<SlotMirror<V>>) -> Option<SlotMap<K, V>> {
    let first = slots.first()?;
    if first.version % 2 == 1 || first.value.is_some() {
        return None;
    }
    let filler = slots.iter().find_map(|s| s.value.clone());
    // A guard on the work: versions are small (a slot reused now and then).
    let cycles: u64 = slots.iter().skip(1).map(|s| (s.version as u64) / 2).sum();
    if cycles > 50_000_000 {
        return None;
    }
    let mut map: SlotMap<K, V> = SlotMap::with_capacity_and_key(slots.len());
    let mut vacant: Vec<K> = Vec::new();
    for (i, s) in slots.into_iter().enumerate().skip(1) {
        let occupied = s.version % 2 == 1;
        if occupied != s.value.is_some() || s.version == 0 {
            return None;
        }
        let value = match s.value {
            Some(v) => v,
            None => filler.clone()?,
        };
        let mut key = map.insert(value);
        if key.data().as_ffi() as u32 as usize != i {
            return None;
        }
        // Up to the occupied version: the saved one, or one below a vacant one.
        let target = if occupied { s.version } else { s.version - 1 };
        for _ in 0..(target - 1) / 2 {
            let v = map.remove(key)?;
            key = map.insert(v);
        }
        if !occupied {
            vacant.push(key);
        }
    }
    for k in vacant {
        map.remove(k)?;
    }
    Some(map)
}

/// `ND_PARSE_DEBUG=1`: say why a save was not parsed on threads.
fn why<T>(o: Option<T>, what: &str) -> Option<T> {
    if o.is_none() && std::env::var_os("ND_PARSE_DEBUG").is_some() {
        eprintln!("save_parallel: {what}");
    }
    o
}

/// A piece's parse, its error said under `ND_PARSE_DEBUG`.
fn piece<T>(r: Result<T, ron::error::SpannedError>, what: &str) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(e) => why(None, &format!("{what}: {e}")),
    }
}

/// The world from a save's RON, parsed on several threads; `None` to parse
/// it the plain way (see the module notes).
pub(super) fn parse_world(text: &str) -> Option<World> {
    parse_world_from(text, PARALLEL_MIN_BYTES)
}

/// `parse_world` for saves of `min_bytes` or more.
fn parse_world_from(text: &str, min_bytes: usize) -> Option<World> {
    if text.len() < min_bytes {
        return None;
    }
    let fields = why(top_fields(text), "not a plain top-level struct")?;
    let find = |name: &str| fields.iter().find(|f| f.name == name);
    let citizens = why(find("citizens"), "no citizens field")?;
    let side: Vec<&Field> = SIDE_FIELDS.iter().filter_map(|n| find(n)).collect();
    // The rest of the world: the text with those fields cut out.
    let mut cuts: Vec<(usize, usize)> = side.iter().map(|f| f.cut).chain(std::iter::once(citizens.cut)).collect();
    cuts.sort_unstable();
    let mut rest = String::with_capacity(text.len() - cuts.iter().map(|c| c.1 - c.0).sum::<usize>());
    let mut at = 0;
    for (a, z) in cuts {
        rest.push_str(&text[at..a]);
        at = z;
    }
    rest.push_str(&text[at..]);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let get = |name: &str| side.iter().find(|f| f.name == name).map(|f| f.value);
    std::thread::scope(|s| {
        let cit = s.spawn(survivable(|| why(parse_slots::<crate::citizens::Citizen>(citizens.value, threads), "citizens' slots").and_then(|v| why(slotmap_from_slots::<CitizenId, _>(v), "citizens' slot map"))));
        let social = get("social").map(|v| s.spawn(survivable(move || piece(ron::from_str::<crate::social::Social>(v), "social"))));
        let insight = get("insight").map(|v| s.spawn(survivable(move || piece(ron::from_str::<crate::insight::Insight>(v), "insight"))));
        let households = get("households").map(|v| s.spawn(survivable(move || piece(ron::from_str::<SlotMap<HouseholdId, Household>>(v), "households"))));
        let vehicles = get("vehicles").map(|v| s.spawn(survivable(move || piece(ron::from_str::<crate::vehicle::Vehicles>(v), "vehicles"))));
        let travel = get("travel").map(|v| s.spawn(survivable(move || piece(ron::from_str::<crate::travel_log::TravelBook>(v), "travel"))));
        let peds = get("peds").map(|v| s.spawn(survivable(move || piece(ron::from_str::<crate::pedestrians::Pedestrians>(v), "peds"))));
        let road_log = get("road_log").map(|v| s.spawn(survivable(move || piece(ron::from_str::<crate::road_traffic::RoadLog>(v), "road_log"))));
        let w: Option<World> = piece(ron::from_str::<World>(&rest), "the rest");
        // Every thread joined before deciding (none left running on a failure).
        let cit = cit.join().ok().flatten();
        let social = social.map(|h| h.join().ok().flatten());
        let insight = insight.map(|h| h.join().ok().flatten());
        let households = households.map(|h| h.join().ok().flatten());
        let vehicles = vehicles.map(|h| h.join().ok().flatten());
        let travel = travel.map(|h| h.join().ok().flatten());
        let peds = peds.map(|h| h.join().ok().flatten());
        let road_log = road_log.map(|h| h.join().ok().flatten());
        let mut w = w?;
        w.citizens = cit?;
        if let Some(v) = social {
            w.social = v?;
        }
        if let Some(v) = insight {
            w.insight = v?;
        }
        if let Some(v) = households {
            w.households = v?;
        }
        if let Some(v) = vehicles {
            w.vehicles = v?;
        }
        if let Some(v) = travel {
            w.travel = v?;
        }
        if let Some(v) = peds {
            w.peds = v?;
        }
        if let Some(v) = road_log {
            w.road_log = v?;
        }
        Some(w)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_map_is_rebuilt_slot_for_slot() {
        // Inserts and removes in a scrambled order: reused slots at higher
        // versions, a free list in no simple order.
        let mut m: SlotMap<CitizenId, u32> = SlotMap::with_key();
        let mut keys = Vec::new();
        let mut x: u64 = 12345;
        for i in 0..2000u32 {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            if !keys.is_empty() && (x >> 33) % 3 == 0 {
                let k = keys.swap_remove((x >> 40) as usize % keys.len());
                m.remove(k);
            } else {
                keys.push(m.insert(i));
            }
        }
        let text = ron::to_string(&m).unwrap();
        let slots: Vec<SlotMirror<u32>> = ron::from_str(&text).unwrap();
        let mut fast: SlotMap<CitizenId, u32> = slotmap_from_slots(slots).expect("rebuilt");
        let mut plain: SlotMap<CitizenId, u32> = ron::from_str(&text).unwrap();
        assert_eq!(ron::to_string(&fast).unwrap(), text);
        // The free lists agree: the next inserts take the same keys.
        for i in 0..1000u32 {
            assert_eq!(fast.insert(i), plain.insert(i));
        }
        assert_eq!(ron::to_string(&fast).unwrap(), ron::to_string(&plain).unwrap());
    }

    #[test]
    fn the_parallel_parse_is_the_plain_parse() {
        let mut w = World::new(WorldConfig::default());
        w.drain_events();
        crate::scenarios::demo_district(&mut w);
        let mut minds = crate::mind::IdleMind;
        for _ in 0..(2 * 1440) {
            w.tick(&mut minds);
        }
        assert!(!w.citizens.is_empty());
        // A few leave, so the citizens' map has vacant slots.
        let gone: Vec<CitizenId> = w.citizens.keys().step_by(7).collect();
        for id in gone {
            w.citizens.remove(id);
        }
        for text in [w.to_save_ron().unwrap(), w.to_ron().unwrap()] {
            let fast = parse_world_from(&text, 0).expect("parsed on threads");
            let plain: World = ron::from_str(&text).unwrap();
            assert_eq!(fast.fingerprint().unwrap(), plain.fingerprint().unwrap());
        }
        // Not the struct this scan knows: the plain way.
        assert!(parse_world_from("(version: 1)", 0).is_none());
        assert!(top_fields("World(a: 1)").is_none());
        let f = top_fields("(
 a: \"x,)\\\"(\", b: [1, (2, 3)], c: 'x', d: ')', e: (livery: r#None, x: 1),
)").unwrap();
        assert_eq!(f.iter().map(|f| (f.name, f.value)).collect::<Vec<_>>(), vec![("a", "\"x,)\\\"(\""), ("b", "[1, (2, 3)]"), ("c", "'x'"), ("d", "')'"), ("e", "(livery: r#None, x: 1)")]);
        // A raw string: left to the plain parse.
        assert!(top_fields("(a: r#\"x)\"#)").is_none());
    }
}
