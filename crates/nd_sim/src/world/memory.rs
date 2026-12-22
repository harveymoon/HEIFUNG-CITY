//! [memory] Heap probe: a hook for `examples/memory_probe` (nd_procgen) to
//! weigh each of the world's fields by cloning it under a counting
//! allocator. Not used by the game.

use super::World;

impl World {
    /// Call `f(name, clone)` for every field of the world, where `clone`
    /// makes and drops a deep copy of that field: the bytes it allocates
    /// are the field's heap size (lengths, not spare capacity). A new field
    /// belongs in the list too (the destructuring below fails to compile
    /// until it is).
    #[allow(clippy::clone_on_copy)]
    pub fn heap_probe(&self, f: &mut dyn FnMut(&'static str, &dyn Fn())) {
        macro_rules! weigh {
            ($($field:ident)*) => {{
                let World { $($field,)* } = self;
                $(f(stringify!($field), &|| {
                    let _ = std::hint::black_box($field.clone());
                });)*
            }};
        }
        weigh!(
            version config clock rng master project parked_projects next_project plan_warnings
            implement_refused parcels parcel_cut planned laid_by load_report next_gesture plan_version plan_cache wages_paid night_left first_put_off town_shops passers roads zones
            lots buildings citizens households traffic walk weather transit rail facilities economy
            services land_value land_value_work events next_seed road_component drive_component connectivity walk_networks deferred_intents stations
            yards halts seller_index seller_index_hour available groceries_for_sale meals_for_sale gyms_open
            landscape land_tile_grounds ports fishing road_z legacy_ways road_inner relief ground bridge_metres bots driving journeys
            peds waiting_cache crowds_cache seats society vehicles enforcement air contamination foot_wear lot_memory cleanups
            industry_bias commercial_bias places concerns districts tourism subway tolls taxis cargo_hubs airports rides streets
            pillars pillar_gaps undercroft crosswalks estate skyline pressure scene identity street_events road_wear
            dirty road_log social social_concern committee path_links corps megablocks shore level_crossings attractions
            freight_queue inbound_unanswered food_need games airlifts dams parks insight travel containers talks cable cable_waiting builders builder_sites food_trucks goods boats job_growth liveability stress talk_effects wild way_surfaces bus_lanes military vegetation wild_cache paintwork
        );
    }
}
