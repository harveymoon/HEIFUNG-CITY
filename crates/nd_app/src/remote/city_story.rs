//! [r25-stories] The city story over the remote API: read or set it
//! (`city_story {story?}`), and the `city_story` field of `new_game` and
//! `generate_city`. A story key or name, `random` (a hash of the city's
//! seed: the same city gets the same story) or `none` (the plain city).

use nd_sim::stories::Story;
use serde_json::{json, Value};

use super::ctx::Ctx;

/// What a `city_story` field asks for: `None` absent, `Some(None)` no story,
/// `Some(Some(s))` a story (`random` resolved with `seed`).
pub(super) fn parse(cmd: &Value, seed: u64) -> Result<Option<Option<Story>>, String> {
    match cmd.get("city_story").or_else(|| cmd.get("story")) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(Value::String(s)) => {
            let k = s.trim().to_ascii_lowercase();
            if k == "none" || k == "no story" || k.is_empty() {
                return Ok(Some(None));
            }
            if k == "random" {
                return Ok(Some(Some(nd_sim::World::random_story(seed))));
            }
            Story::parse(s).map(|s| Some(Some(s))).ok_or_else(|| format!("unknown story {s:?}; one of random, none, {}", Story::ALL.iter().map(|s| s.key()).collect::<Vec<_>>().join(", ")))
        }
        Some(_) => Err("city_story: a story key, random or none".into()),
    }
}

/// The city story in JSON.
pub(super) fn json_of(w: &nd_sim::World) -> Value {
    let d = &w.districts;
    match d.city.as_ref().and_then(|c| c.story.map(|s| (c, s))) {
        Some((c, s)) => json!({
            "story": s.key(),
            "label": s.label(),
            "pitch": s.backstory(),
            "sets": s.sets(),
            "height_limit": c.height_limit,
            "policies": c.policies.summary(),
            "air_rights": c.policies.air_rights,
            "landmark": c.landmark.map(|b| format!("{b:?}")),
            "levied_yesterday": c.books.levied_yesterday(),
            "spent_yesterday": c.books.spent_yesterday(),
            "asked": d.city_story_asked,
        }),
        None => json!({ "story": Value::Null, "label": "No story", "asked": d.city_story_asked }),
    }
}

/// `city_story {story?}`: without `story` the city's story; with it, set it
/// (new building and rebuilds take it; standing buildings keep their look).
pub(super) fn command(cmd: &Value, ctx: &mut Ctx) -> Result<Value, String> {
    let w = &mut ctx.sim.world;
    let seed = nd_sim::hash::mix(w.config.seed, w.clock.tick);
    if let Some(s) = parse(cmd, seed)? {
        w.set_city_story(s);
        ctx.tools.status = format!("City story: {}", s.map_or("No story", |s| s.label()));
    }
    Ok(json_of(&ctx.sim.world))
}
