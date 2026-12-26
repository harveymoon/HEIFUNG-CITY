//! Ships: sailing, calling and ferry riders.

use super::*;

use crate::ports::FerryEstimate;

/// [r4-flags-sim] A ship coming in holds this far short of a berth another
/// ship is lying at, and the room it wants between hulls there.
const BERTH_HOLD: f32 = 140.0;
const BERTH_CLEAR: f32 = 6.0;
/// [r4-flags-sim] How far to the right of a route ferries and freighters
/// keep (`keep_to_starboard`), eased over `STARBOARD_EASE` from each end,
/// with `STARBOARD_BEAM` of water beyond; points every `STARBOARD_STEP`.
const STARBOARD_FERRY: f32 = 22.0;
const STARBOARD_FREIGHTER: f32 = 30.0;
const STARBOARD_EASE: f32 = 180.0;
const STARBOARD_BEAM: f32 = 10.0;
const STARBOARD_STEP: f32 = 60.0;

impl World {
    /// Sail ships, dispatch new ones on their headways, land freight and
    /// ferry passengers.
    pub(in crate::world) fn step_ships(&mut self) {
        if self.ports.ports.is_empty() && self.ports.ships.is_empty() {
            return;
        }
        let tick = self.clock.tick;
        if tick % 10 == 3 {
            self.dispatch_ships();
        }
        let ids: Vec<crate::ports::ShipId> = self.ports.ships.keys().collect();
        // [r4-flags-sim] Where every big ship lies now, so one coming in
        // to a berth another is lying at (or about to leave) holds off
        // until it is clear instead of sailing into it (Harvey: "boats are
        // overlapping, there should be a queue").
        // [r25-realmin] Worked out for all of them at once (`berth_holds`),
        // so two that would each wait for the other do not stand there for
        // good.
        let holds = self.berth_holds();
        // [r19-port] (F13) Room left on each shipping port's quay for a
        // freighter's imports.
        let quay_free: BTreeMap<BuildingId, usize> = self.quay_free_room();
        // [r19-port] Freighters on their way in: (ship, port, metres to the berth).
        let waiting_for: Vec<(crate::ports::ShipId, BuildingId, f32)> = self.ports.ships.iter().filter(|(_, s)| s.kind == ShipKind::Freighter && !s.docked).map(|(id, s)| (id, s.port, s.berth_s - s.s)).collect();
        let mut docked = Vec::new();
        let mut done = Vec::new();
        let mut returned = Vec::new();
        // [ferry-islands] Ferries standing at a pier for another terminal
        // take on whoever has come down to it since (every few minutes).
        let mut boarding: Vec<(crate::ports::ShipId, BuildingId, BuildingId)> = Vec::new();
        for id in ids {
            let ship = &mut self.ports.ships[id];
            ship.prev_s = ship.s;
            if ship.dwell > 0 {
                ship.dwell -= 1;
                if ship.kind.is_ferry() && ship.dwell % 4 == 0 && !ship.home {
                    if let Some(to) = ship.to {
                        if !ship.docked && ship.s <= 0.0 {
                            boarding.push((id, ship.port, to));
                        } else if ship.docked && ship.dwell > 0 {
                            boarding.push((id, to, ship.port));
                        }
                    }
                }
                continue;
            }
            let total = crate::geom::path_length(&ship.path);
            if ship.home {
                // [ferries] Unloaded at its own pier after a run: done.
                done.push(id);
                continue;
            }
            // [ferries] Out of sight beyond the map edge the run is hurried
            // along, so the next town is hours away, not half a day.
            let off_map = ship.remote.is_some() && {
                let p = ship.pose().0;
                self.landscape.beyond_map_edge(p, 400.0)
            };
            if ship.kind.is_big() {
                // The berth it is making for: the far one, then home.
                let goal_s = if ship.docked { total } else { ship.berth_s };
                let to_go = goal_s - ship.s;
                if holds.contains(&id) && to_go > 0.0 && to_go <= BERTH_HOLD + ship.speed {
                    continue;
                }
                // [r19-port] (F13) No room on the quay for its imports: it
                // lies at anchor out at sea until there is.
                if ship.kind == ShipKind::Freighter && !ship.docked {
                    let need = ship.boxes_in as usize;
                    let full = quay_free.get(&ship.port).is_some_and(|&free| need > free);
                    let since = self.ports.anchored.get(&id).copied();
                    let waited = since.map_or(0, |t| tick.saturating_sub(t));
                    // Behind another freighter for the same port waiting
                    // (or nearer in): a berth's length further out.
                    let ahead = waiting_for.iter().filter(|&&(o, p, togo)| o != id && p == ship.port && (togo, o) < (to_go, id)).count();
                    let anchor = ports::ANCHOR_SHORT + ports::ANCHOR_GAP * ahead as f32;
                    if full && to_go > 0.0 && to_go <= anchor + ship.speed && waited < ports::ANCHOR_MAX_MINUTES {
                        self.ports.anchored.entry(id).or_insert(tick);
                        continue;
                    }
                    if since.is_some() && !full {
                        self.ports.anchored.remove(&id);
                    }
                }
            }
            ship.s += ship.speed * if off_map { ports::OFF_MAP_SPEEDUP } else { 1.0 };
            if ship.remote.is_some() && ship.docked && ship.s >= total {
                // Back from the town off the map: tie up and let them off.
                ship.s = total;
                ship.home = true;
                ship.dwell = ports::FERRY_UNLOAD;
                returned.push(id);
                continue;
            }
            if !ship.docked && ship.s >= ship.berth_s {
                ship.s = ship.berth_s;
                ship.docked = true;
                self.ports.anchored.remove(&id);
                ship.dwell = match ship.kind {
                    ShipKind::Freighter => ports::FREIGHTER_DWELL,
                    ShipKind::Ferry | ShipKind::CarFerry => ship.kind.ferry_dwell(),
                    // [economy] out on the fishing ground, or at anchor
                    ShipKind::FishingBoat | ShipKind::Yacht | ShipKind::Sailboat => crate::world::waterfront::boat_dwell(ship.kind),
                };
                docked.push(id);
            } else if ship.s >= total {
                done.push(id);
            }
        }
        for id in docked {
            self.ship_docked(id);
        }
        // [r8] The quay crane works the real boxes, one move at a time.
        self.step_ship_boxes();
        for id in returned {
            let (port, town) = {
                let s = &self.ports.ships[id];
                (s.port, s.remote.unwrap_or(0))
            };
            self.ferry_returned(port, town);
        }
        for (id, at, to) in boarding {
            self.ferry_board(id, at, to);
            // [r18-ferries] And cars come up the ramp while it stands there.
            self.ferry_load_cars(id, at, to);
        }
        for id in done {
            // [ferry-islands] Home from a run across town: riders for here
            // step off, and the loads for here come ashore.
            let (port, ferry) = self.ports.ships.get(id).map_or((BuildingId::default(), false), |s| (s.port, s.kind.is_ferry() && s.to.is_some()));
            if ferry {
                self.ferry_unload_freight(id, port);
                self.ferry_unload_cars(id, port);
                self.ferry_set_down(id, port);
            }
            // [r18-ferries] Anything still on its deck (its terminal gone)
            // drives off here.
            self.ferry_deck_left(id, port);
            // Anyone left aboard (their pier has gone): off here.
            let left = self.ports.ships.get_mut(id).map(|s| std::mem::take(&mut s.riders)).unwrap_or_default();
            for p in left {
                if self.citizens.get(p).is_some_and(|c| matches!(c.activity, Activity::OnFerry { .. })) {
                    self.step_off_ferry(p, port);
                }
            }
            let cargo = self.ports.ships.get_mut(id).filter(|s| s.kind.is_ferry()).map(|s| std::mem::take(&mut s.cargo)).unwrap_or_default();
            for c in cargo {
                self.deliver(c);
            }
            // [r8] Its boxes leave with it.
            self.boxes_ship_left(id);
            self.ports.ships.remove(id);
            self.ports.anchored.remove(&id);
            self.ports.crane_held.remove(&id);
        }
        self.ports.stats.ships_out = self.ports.ships.len() as u32;
    }

    /// [r4-flags-sim] The big ships that hold off this tick: within
    /// `BERTH_HOLD` of the berth they make for (the far one, then home)
    /// while another big ship lies there, nearer it than they are (ties by
    /// id; [ferry-islands] two coming in to the same pier used to hold off
    /// for each other for good). [r19-flags] Ferries lie alongside, either
    /// side of the pier: one on the far side leaves room (their beams, not
    /// their lengths, apart). [r25-realmin] Two making for different
    /// berths can still each be nearer the other's than its own (two car
    /// ferries home to one terminal, crossing to their own sides): of such
    /// a pair the lower id goes in, so they never wait on each other.
    pub(in crate::world) fn berth_holds(&self) -> std::collections::BTreeSet<crate::ports::ShipId> {
        struct Big {
            id: crate::ports::ShipId,
            at: Vec2,
            len: f32,
            goal: Vec2,
            near: bool,
            alongside: bool,
        }
        let big: Vec<Big> = self
            .ports
            .ships
            .iter()
            .filter(|(_, s)| s.kind.is_big())
            .map(|(id, s)| {
                let goal_s = if s.docked { crate::geom::path_length(&s.path) } else { s.berth_s };
                let to_go = goal_s - s.s;
                Big { id, at: s.pose().0, len: s.length(), goal: s.pose_at(goal_s).0, near: s.dwell == 0 && !s.home && to_go > 0.0 && to_go <= BERTH_HOLD + s.speed, alongside: s.home_quay.is_some() }
            })
            .collect();
        // Would `a` hold off for `b`?
        let waits = |a: &Big, b: &Big| {
            let room = if a.alongside { 0.3 * 0.5 * (a.len + b.len) + BERTH_CLEAR } else { 0.5 * (a.len + b.len) + BERTH_CLEAR };
            let d = b.at.distance(a.goal);
            a.near && a.id != b.id && d < room && (d, b.id) < (a.at.distance(a.goal), a.id)
        };
        big.iter().filter(|a| big.iter().any(|b| waits(a, b) && !(waits(b, a) && a.id < b.id))).map(|a| a.id).collect()
    }

    pub(super) fn dispatch_ships(&mut self) {
        let tick = self.clock.tick;
        let minute = self.clock.minute_of_day() as u32;
        let ports_now: Vec<(PortId, Port)> = self.ports.ports.iter().map(|(id, p)| (id, p.clone())).collect();
        self.ports.stats.ports = ports_now.iter().filter(|(_, p)| p.kind == PortKind::ShippingPort).count() as u32;
        self.ports.stats.terminals = ports_now.iter().filter(|(_, p)| p.kind.is_ferry()).count() as u32;
        self.ports.stats.waiting_cargo = self.ports.inbound.len() as u32;
        // [economy] Marina and fishing boats do not count against the ships.
        // [r42-transit] Nor do the ferries, which each terminal's fleet
        // bounds (`ferry_fleet`): five terminals' boats kept the freighters
        // out and each other in.
        let freighters = self.ports.ships.values().filter(|s| s.kind == ShipKind::Freighter).count();
        // [ferry-islands] Residents on the piers, by crossing.
        // [r18-ferries] And the vehicles in the lanes for the car ferry.
        let queues = self.ferry_demand();
        for (pid, port) in &ports_now {
            if !matches!(port.kind, PortKind::ShippingPort | PortKind::FerryTerminal | PortKind::FerryTerminalLarge) {
                continue;
            }
            // [dock-access] A ferry terminal's boats run on the water alone.
            if !port.sails() || (port.kind == PortKind::ShippingPort && freighters >= ports::MAX_SHIPS) {
                continue;
            }
            let Some(b) = port.building else { continue };
            if self.buildings.get(b).is_none_or(|x| x.is_derelict()) {
                continue;
            }
            // [ferries] A terminal runs two boats, one away while the next
            // sails, but never two at its pier at once.
            let mine = self.ports.ships.values().filter(|s| s.port == b).count();
            // [r4-flags-sim] Any big ship at the pier: a visitor from
            // another terminal lies there too.
            let at_pier = self.ports.ships.values().any(|s| s.kind.is_big() && s.pose().0.distance(port.berth) < 40.0);
            // [r19-port] (F12) A shipping port with loads piling up gets a
            // second freighter while the first is there (it waits its turn
            // off the berth, in sight).
            let backlog = self.ports.inbound.iter().filter(|(p, _)| *p == b).count() >= ports::SECOND_SHIP_LOADS;
            let busy = match port.kind {
                PortKind::ShippingPort => mine >= 2 || (mine > 0 && !backlog),
                PortKind::FerryTerminal | PortKind::FerryTerminalLarge => at_pier || mine >= self.ferry_fleet(b),
                _ => true,
            };
            if busy {
                continue;
            }
            match port.kind {
                PortKind::ShippingPort => {
                    let waiting = self.ports.inbound.iter().any(|(p, _)| *p == b);
                    let due = tick.saturating_sub(port.last_sailing) >= ports::FREIGHT_HEADWAY && (waiting || tick.saturating_sub(port.last_sailing) >= ports::FREIGHT_HEADWAY * 2);
                    if !due {
                        continue;
                    }
                    let Some(out) = self.landscape.water_route(port.berth, None) else { continue };
                    // [sc-cross] Out by a way with room under its bridges
                    // for the freighter's 10.3 m air draft when there is
                    // one (another edge of the map); else the nearest, as
                    // before (its low bridges are listed in `docs/scale/cross.md`).
                    let hull = ShipKind::Freighter.hull();
                    let out = if self.low_bridge_on(&out, hull).is_some() { self.landscape.water_routes_out(port.berth).into_iter().map(|(_, r)| r).find(|r| self.low_bridge_on(r, hull).is_none()).unwrap_or(out) } else { out };
                    let out = self.fairways().keep(&out, hull);
                    // In from elsewhere, to the berth, and back out.
                    let inbound: Vec<Vec2> = out.iter().rev().copied().collect();
                    let mut path = self.keep_to_starboard(&inbound, STARBOARD_FREIGHTER, hull);
                    let berth_s = crate::geom::path_length(&path);
                    path.extend(self.keep_to_starboard(&out, STARBOARD_FREIGHTER, hull).into_iter().skip(1));
                    // [r19-port] (F12) As many of the port's loads as its
                    // deck takes (`SHIP_BOXES`), oldest first; the rest wait
                    // for the next freighter.
                    let cargo: Vec<Cargo> = {
                        let mut taken = Vec::new();
                        let mut rest = Vec::new();
                        let mut boxes = 0u32;
                        for (p, c) in std::mem::take(&mut self.ports.inbound) {
                            let n = crate::containers::boxes_for_load(c.amount) as u32;
                            if p == b && (taken.is_empty() || boxes + n <= ports::SHIP_BOXES) {
                                boxes += n;
                                taken.push(c);
                            } else {
                                rest.push((p, c));
                            }
                        }
                        self.ports.inbound = rest;
                        taken
                    };
                    let speed = self.config.metres_per_tick(ports::FREIGHTER_SPEED);
                    let color = self.rng.random_range(0..6);
                    // [berthing] Broadside at the pier head; the crane lands
                    // its imports and loads the city's exports.
                    let from = out.get(1).copied().unwrap_or(port.berth + port.seaward);
                    let quay = Some(port.quay_for(from));
                    // [r37-econ] (audit item 40) Boxes as the deck counted them.
                    let boxes_in = cargo.iter().map(|c| crate::containers::boxes_for_load(c.amount) as u32).sum::<u32>().min(ports::SHIP_BOXES);
                    // [r8] What it takes on is chosen alongside (the boxes
                    // of exports and the empties there then): nothing leaves
                    // the quay until the crane lifts it aboard.
                    let sid = self.ports.ships.insert(Ship { kind: ShipKind::Freighter, path, s: 0.0, prev_s: 0.0, speed, dwell: 0, port: b, to: None, cargo, passengers: 0, docked: false, berth_s, color, remote: None, home: false, quay, boxes_in, boxes_out: 0, cars: 0, riders: Vec::new(), home_quay: None, clear: Default::default() });
                    // [r8] Its import boxes aboard, as records, in crane order.
                    let cargo = self.ports.ships[sid].cargo.clone();
                    let n = self.boxes_board_ship(sid, b, &cargo);
                    if n > 0 {
                        self.ports.ships[sid].boxes_in = n;
                    }
                    self.ports.ports[*pid].last_sailing = tick;
                }
                // [economy] Boats are sent by `World::step_boats`.
                PortKind::MarinaSmall | PortKind::MarinaLarge | PortKind::FishingPortSmall | PortKind::FishingPortLarge => {}
                PortKind::FerryTerminal | PortKind::FerryTerminalLarge => {
                    // [r4-timetable] The terminal's own timetable: its hours
                    // and the headway of the part of the day it is in.
                    // [ferry-islands] While the boats run, a crowded pier for
                    // a crossing gets an extra sailing (at most every
                    // `EXTRA_SAILING_GAP` minutes).
                    // And before the boats stop for the night, anyone left
                    // on either pier for a crossing gets the last boat.
                    // [r18-ferries] (`sailing_gap`) And an emergency unit in
                    // the lanes gets a boat at once, day or night. A sailing
                    // before its headway is up is an extra one, and costs.
                    let closing = port.ferry_headway_at(minute).is_some() && port.ferry_headway_at((minute + super::islands::LAST_SWEEP) % 1440).is_none();
                    let Some((gap, regular)) = self.sailing_gap(port, b, minute, &queues) else { continue };
                    let since = tick.saturating_sub(port.last_sailing);
                    if since < gap {
                        continue;
                    }
                    let extra = since < regular;
                    // [ferries] Take turns: a run to a town off the map,
                    // then one to the next terminal in town, and so on;
                    // with only one kind, that kind every time.
                    let others: Vec<(BuildingId, Vec2)> = ports_now.iter().filter(|(oid, o)| oid != pid && o.kind.is_ferry() && o.sails()).filter_map(|(_, o)| o.building.map(|ob| (ob, o.berth))).collect();
                    let turn = port.sailings as usize;
                    // [ferry-islands] A terminal serving an island sails
                    // across in the rush hours.
                    let remote_turn = self.remote_turn(port, others.is_empty(), turn, minute);
                    let mut chosen: Option<(Option<BuildingId>, Option<u8>, Vec<Vec2>)> = None;
                    // [ferry-islands] Boats go where the queue is: the
                    // terminal with the most residents waiting for a crossing
                    // to or from here, once enough are waiting.
                    // [r18-ferries] (`called_to`) An emergency unit's crossing first.
                    let other_ids: Vec<BuildingId> = others.iter().map(|o| o.0).collect();
                    if let Some(ob) = self.called_to(b, &other_ids, &queues, closing) {
                        if let Some(&(_, ob_berth)) = others.iter().find(|o| o.0 == ob) {
                            if let Some(route) = self.landscape.water_route(port.berth, Some(ob_berth)) {
                                chosen = Some((Some(ob), None, route));
                            }
                        }
                    }
                    let out_of_town = || {
                        let k = (turn / 2) % port.remote.len().max(1);
                        let edge = port.remote.get(k)?.edge;
                        self.landscape.water_routes_out(port.berth).into_iter().find(|(e, _)| *e == edge).map(|(_, r)| (None, Some(k as u8), r))
                    };
                    if remote_turn && chosen.is_none() {
                        chosen = out_of_town();
                    }
                    if chosen.is_none() {
                        let start = turn / 2;
                        for k in 0..others.len() {
                            let (ob, ob_berth) = others[(start + k) % others.len()];
                            if let Some(route) = self.landscape.water_route(port.berth, Some(ob_berth)) {
                                chosen = Some((Some(ob), None, route));
                                break;
                            }
                        }
                    }
                    // [r42-transit] No other terminal its water reaches (two
                    // on different waters): out of town again. The turn never
                    // came round, and neither terminal of Harvey's DC2 sent a
                    // boat again, with the visitors for home waiting on the
                    // piers.
                    if chosen.is_none() {
                        chosen = out_of_town();
                    }
                    let Some((to, remote, route)) = chosen else { continue };
                    // [r4-flags-sim] Out and back each on its own right
                    // hand side, so boats meeting on a route pass apart.
                    // [r39-people] (PT31-14) Clear of the beaches, the
                    // piers and the shallows (`Fairways`).
                    let kind = port.kind.ferry_ship();
                    let hull = kind.hull();
                    let route = self.fairways().keep(&route, hull);
                    let mut path = self.keep_to_starboard(&route, STARBOARD_FERRY, hull);
                    let berth_s = crate::geom::path_length(&path);
                    let back: Vec<Vec2> = route.iter().rev().copied().collect();
                    path.extend(self.keep_to_starboard(&back, STARBOARD_FERRY, hull).into_iter().skip(1));
                    let speed = self.config.metres_per_tick(ports::FERRY_SPEED);
                    // Locals hopping across town, and on a run off the map
                    // whoever is waiting at the pier to leave.
                    // [dock-access] Nobody can get to or away from a pier
                    // whose terminal is off the roads: those boats sail empty.
                    let reachable = |x: BuildingId| ports_now.iter().any(|(_, o)| o.building == Some(x) && o.works());
                    let on_pier = if reachable(b) && to.is_none_or(reachable) { self.pier_locals(port, b, to, minute, since) } else { 0.0 };
                    // [review] Whoever waits on the pier boards first; the
                    // day-trippers among them paid both legs at the terminal
                    // (`board_day_trip`) and pay nothing more. Those the boat
                    // cannot take wait for the next run (they vanished).
                    let (mut out, mut out_prepaid) = (0, 0);
                    if remote.is_some() {
                        let leaving = self.ports.boarding.remove(&b).unwrap_or(0);
                        let prepaid = self.ports.prepaid.remove(&b).unwrap_or(0).min(leaving);
                        out = leaving.min(port.kind.ferry_capacity());
                        out_prepaid = prepaid.min(out);
                        if leaving > out {
                            self.ports.boarding.insert(b, leaving - out);
                        }
                        if prepaid > out_prepaid {
                            self.ports.prepaid.insert(b, prepaid - out_prepaid);
                        }
                        self.ports.stats.remote_sailings_today += 1;
                    }
                    // [ferries] (D6) A large terminal's boats take more, and
                    // a car ferry drives cars aboard too.
                    // [r42-transit] The rest wait for the next, as long as
                    // they have patience for; those who give up are missed.
                    let locals = (on_pier as u32).min(port.kind.ferry_capacity() - out);
                    let stay = (on_pier - locals as f32).min(self.pier_rate(port, b, to, minute) * ports::PIER_PATIENCE);
                    let gave_up = (on_pier - locals as f32 - stay).max(0.0).round() as u32;
                    self.ports.ports[*pid].left_behind = stay;
                    let riders = out + locals;
                    // [r18-ferries] Between terminals in town the deck takes the
                    // real queue (`ferry_load_cars` below); the estimate is
                    // left for the runs to the towns off the map.
                    let cars = if port.kind.car_deck() > 0 && reachable(b) && port.road_connected && to.is_none() { self.ferry_cars(b, to, riders, port.kind.car_deck()) } else { 0 };
                    let fares = (riders - out_prepaid) as f32 * ports::FERRY_FARE + cars as f32 * ports::CAR_FERRY_FARE;
                    self.ports.stats.cars_ferried_today += cars;
                    // Ferry fares are public transport income, booked with the bus fares.
                    self.economy.credit_item(Flow::BusFares, fares, Item::Building(b));
                    self.ports.stats.ferry_riders_today += riders;
                    self.ports.stats.ferry_fares_today += fares;
                    self.ports.count_line_riders(b, to, remote, riders);
                    // [r18-ferries] Waits timed: the locals turned up at the pier
                    // since the last boat (half that on average, at most half
                    // a headway); those leaving for the towns off the map the same.
                    let each = (since.min(regular.min(4 * 60)) / 2) as u32;
                    let tl = &mut self.ports.ports[*pid].timeline;
                    tl.board(minute / 60, riders, riders * each);
                    tl.run(minute / 60, 1);
                    if gave_up > 0 {
                        tl.miss(minute / 60, gave_up);
                    }
                    if extra {
                        self.ports.ports[*pid].extra_today += 1;
                        self.ports.stats.extra_sailings_today += 1;
                        self.ports.stats.extra_sailing_cost_today += super::timetables::FERRY_RUN_COST;
                        self.economy.debit_item(Flow::TransitUpkeep, super::timetables::FERRY_RUN_COST, Item::Building(b));
                    }
                    // [r19-flags] Flag 29: alongside the pier, one side or the
                    // other by turns at home (two boats in lie either side);
                    // at a terminal in town on the side it comes in on. [r46-fix]
                    // Where the far bank is too near to swing around the
                    // pier's head, at home too.
                    let len = Ship::length_of(kind);
                    // A side another ferry lies at (or is bound for) is taken:
                    // the other one, if that is free.
                    let side_taken = |o: &Port, side: f32| {
                        self.ports.ships.values().filter(|sh| sh.kind.is_ferry()).flat_map(|sh| [sh.home_quay, sh.quay]).flatten().any(|q| q.at.distance(o.berth) < 120.0 && (q.at - o.pier[0]).dot(o.along).signum() == side)
                    };
                    let lies = |o: &Port, want: f32| {
                        let full = o.ferry_quay(len, if side_taken(o, want) && !side_taken(o, -want) { -want } else { want });
                        let quay = self.lane_in_water(full, len);
                        (quay, quay == full)
                    };
                    let comes_in = |o: &Port, s: f32| if (crate::geom::point_along(&path, (s - ports::BERTH_TURN).max(0.0)).0 - o.berth).dot(o.along) >= 0.0 { 1.0 } else { -1.0 };
                    let home_quay = Some(match lies(port, if port.sailings % 2 == 0 { 1.0 } else { -1.0 }) {
                        (quay, true) => quay,
                        _ => lies(port, comes_in(port, crate::geom::path_length(&path))).0,
                    });
                    let quay = to.and_then(|ob| ports_now.iter().find(|(_, o)| o.building == Some(ob))).map(|(_, o)| lies(o, comes_in(o, berth_s)).0);
                    let sid = self.ports.ships.insert(Ship { kind, path, s: 0.0, prev_s: 0.0, speed, dwell: kind.ferry_dwell(), port: b, to, cargo: Vec::new(), passengers: riders, docked: false, berth_s, color: 0, remote, home: false, quay, boxes_in: 0, boxes_out: 0, cars, riders: Vec::new(), home_quay, clear: Default::default() });
                    let p = &mut self.ports.ports[*pid];
                    p.last_sailing = tick;
                    p.sailings += 1;
                    p.boats_today = p.boats_today.max(mine as u32 + 1);
                    // [ferry-islands] Residents waiting on the pier for the
                    // other terminal board first (the locals' count above
                    // makes room for them), and loads for there go aboard.
                    if let Some(t) = to {
                        let cap = port.kind.ferry_capacity();
                        self.ports.ships[sid].passengers -= locals;
                        self.ferry_board(sid, b, t);
                        let s = &mut self.ports.ships[sid];
                        s.passengers += locals.min(cap.saturating_sub(s.passengers));
                        self.ferry_load_freight(sid, b, t);
                        self.ferry_load_cars(sid, b, t);
                    }
                }
            }
        }
    }

    /// [r46-fix] `q` with its lane no longer than the water ahead of a ship of
    /// length `len` lets it be: across a narrow river there is no room to swing
    /// around the pier's head.
    pub(in crate::world) fn lane_in_water(&self, q: ports::Quay, len: f32) -> ports::Quay {
        let wet = |lane: f32| self.landscape.is_water(q.at + q.dir * (lane + len * 0.5 + 4.0));
        let steps = (q.lane / 2.0).ceil() as i32;
        let free = (0..=steps).map(|k| (k as f32 * 2.0).min(q.lane)).take_while(|d| wet(*d)).last();
        ports::Quay { lane: free.unwrap_or(0.0), ..q }
    }

    /// [r4-flags-sim] `route` kept `side` metres to the right of the way
    /// it runs, eased in and out over `STARBOARD_EASE` from each end (it
    /// still leaves from and comes in to the pier), only where there is
    /// water there with room for the hull (half as far, or on the line
    /// itself, where the channel is narrower). Ships on the same water
    /// going opposite ways then pass each other instead of through.
    pub(super) fn keep_to_starboard(&self, route: &[Vec2], side: f32, hull: HullNeeds) -> Vec<Vec2> {
        if route.len() < 2 {
            return route.to_vec();
        }
        // A point every `STARBOARD_STEP` or so, so a long straight leg can bend out.
        let mut pts: Vec<Vec2> = vec![route[0]];
        for w in route.windows(2) {
            let n = (w[0].distance(w[1]) / STARBOARD_STEP).ceil().max(1.0) as usize;
            for k in 1..=n {
                pts.push(w[0].lerp(w[1], k as f32 / n as f32));
            }
        }
        let total = crate::geom::path_length(&pts);
        let edge = self.landscape.land_half() - 40.0;
        let wet = |p: Vec2| p.x.abs().max(p.y.abs()) > edge || self.landscape.is_water(p);
        let fairways = self.fairways();
        let ends = [route[0], route[route.len() - 1]];
        let mut along = 0.0;
        let last = pts.len() - 1;
        let mut out = Vec::with_capacity(pts.len());
        for i in 0..pts.len() {
            if i > 0 {
                along += pts[i].distance(pts[i - 1]);
            }
            let p = pts[i];
            let x = (along.min(total - along) / STARBOARD_EASE).clamp(0.0, 1.0);
            let ease = x * x * (3.0 - 2.0 * x);
            if i == 0 || i == last || ease <= 0.0 {
                out.push(p);
                continue;
            }
            let d = (pts[i + 1] - pts[i - 1]).normalize_or_zero();
            let right = Vec2::new(d.y, -d.x);
            let q = [1.0, 0.5].into_iter().map(|f| side * f * ease).find(|&o| wet(p + right * o) && wet(p + right * (o + STARBOARD_BEAM)) && !fairways.foul(p + right * o, hull, &ends)).map_or(p, |o| p + right * o);
            out.push(q);
        }
        // [r42-bridges] Each point is moved over on its own: a leg between
        // two of them that would cut under the low end of a bridge, or
        // through its tower, goes back to the route's own line.
        loop {
            let mut back = false;
            for i in 1..out.len() {
                if (out[i - 1], out[i]) != (pts[i - 1], pts[i]) && fairways.hits_bridge(out[i - 1], out[i], hull) {
                    (out[i - 1], out[i]) = (pts[i - 1], pts[i]);
                    back = true;
                }
            }
            if !back {
                return out;
            }
        }
    }

    /// [r42-transit] Locals a minute who come to `port`'s pier (`b`) for the
    /// boat to `to` (None: a town off the map) at `minute` of the day
    /// (`pier_crowd` of the people whose pier it is, half as many again in the
    /// rushes and fewer in the evening), a few more for the towns.
    fn pier_rate(&self, port: &Port, b: BuildingId, to: Option<BuildingId>, minute: u32) -> f32 {
        let near = self.building_entrance(b).map_or(0, |e| self.pier_people(e, Some(b)));
        // Out to elsewhere draws a few more locals (visitors, commuters
        // and day trippers are counted as they board).
        let base = if to.is_none() { 6.5 } else { 4.5 };
        Self::pier_crowd(near, base, port.kind) * Self::pier_hour(minute) / ports::FERRY_HEADWAY as f32
    }

    /// [r42-transit] The residents whose ferry terminal is the one at `at`
    /// (`but`, once built): they live within 500 m and no other is nearer.
    /// Each counts at one pier, whichever of its boats they take. (They were
    /// counted in full at both ends of every crossing: 50,000 a day gave up on
    /// the piers of a city of 19,000.)
    fn pier_people(&self, at: Vec2, but: Option<BuildingId>) -> usize {
        let others: Vec<Vec2> = self.ports.ports.values().filter(|p| p.kind.is_ferry() && p.works() && p.building != but).filter_map(|p| self.building_entrance(p.building?)).collect();
        self.citizens
            .values()
            .filter_map(|c| self.building_entrance(c.home?))
            .filter(|p| {
                let d = p.distance(at);
                d < 500.0 && others.iter().all(|o| o.distance(*p) >= d)
            })
            .count()
    }

    /// [r42-transit] Locals who come for a ferry of `kind` in `FERRY_HEADWAY`
    /// minutes: a twelfth of the `near` whose pier it is and `base` from
    /// elsewhere, never more than fill one boat; a large terminal draws from
    /// further.
    fn pier_crowd(near: usize, base: f32, kind: PortKind) -> f32 {
        (near as f32 / 12.0 + base).min(ports::FERRY_CAPACITY as f32) * kind.ferry_capacity() as f32 / ports::FERRY_CAPACITY as f32
    }

    /// [r42-transit] How busy the piers are at `minute` of the day against
    /// the mean of the ferries' hours.
    fn pier_hour(minute: u32) -> f32 {
        let within = |(a, b): (u32, u32)| (a..b).contains(&(minute % 1440));
        if within(crate::timetable::AM_RUSH) || within(crate::timetable::PM_RUSH) {
            1.5
        } else if minute % 1440 >= crate::timetable::PM_RUSH.1 {
            0.6
        } else {
            0.8
        }
    }

    /// [r42-transit] Locals on `port`'s pier for the boat now leaving for
    /// `to`: those the last one left behind and those who came in the
    /// `since` minutes after it (nobody waits past `PIER_PATIENCE`). How many
    /// ride used to be a number for each boat, whatever the gap, up to 150:
    /// a boat every half hour would have carried three times the riders of
    /// one every 90 minutes, and nobody was seen to be left behind.
    pub(super) fn pier_locals(&self, port: &Port, b: BuildingId, to: Option<BuildingId>, minute: u32, since: u64) -> f32 {
        let minutes = (since as f32).min(ports::PIER_PATIENCE);
        port.left_behind + self.pier_rate(port, b, to, minute) * minutes
    }

    /// [r42-transit] Ferries terminal `b` may have out: as many as it takes to
    /// keep its shortest headway on its longest run, there and back, across
    /// town or off the map (`Port::longest_run`), from `FERRIES_PER_TERMINAL`
    /// (in its upkeep) to `FERRY_FLEET_MAX` (`FERRY_BOAT_PER_DAY` for each that
    /// sails).
    pub fn ferry_fleet(&self, b: BuildingId) -> usize {
        let least = ports::FERRIES_PER_TERMINAL;
        let Some(port) = self.ports.port_of(b) else { return least };
        let headway = port.schedule().peak(crate::timetable::Kind::Ferry).max(1) as f32;
        ((port.longest_run / headway).ceil() as usize).clamp(least, ports::FERRY_FLEET_MAX)
    }

    /// [ferries] (D6) Cars driven aboard a car ferry: a share of the
    /// passengers bring their car, more on a run out of town; the deck
    /// takes `deck`. Seeded by the terminal and the tick.
    pub(super) fn ferry_cars(&self, from: BuildingId, to: Option<BuildingId>, riders: u32, deck: u32) -> u32 {
        let h = crate::hash::mix(self.clock.tick ^ 0xCA2F, { use slotmap::Key; from.data().as_ffi() });
        let share = if to.is_none() { 0.22 } else { 0.1 };
        ((riders as f32 * share) as u32 + (h % 5) as u32).min(deck)
    }

    /// [ferries] (D6) What a ferry terminal of `kind` at `p` would carry:
    /// the people within its reach, the towns off the map its water runs
    /// to, the terminals it would link, and riders (and cars) a day at
    /// today's numbers. None where it cannot go.
    pub fn ferry_estimate(&self, kind: PortKind, p: Vec2) -> Option<FerryEstimate> {
        if !kind.is_ferry() {
            return None;
        }
        let port = self.plan_port(kind, p).ok()?;
        let near = self.pier_people(port.berth, None);
        let towns = self.landscape.water_routes_out(port.berth).len().min(2) as u32;
        let terminals = self.ports.ports.values().filter(|o| o.kind.is_ferry() && o.sails() && self.landscape.water_route(port.berth, Some(o.berth)).is_some()).count() as u32;
        let sailings = if towns + terminals == 0 { 0 } else { ((ports::FERRY_SERVICE_END - ports::FERRY_SERVICE_START) as u64 / ports::FERRY_HEADWAY) as u32 };
        let per = Self::pier_crowd(near, if towns > 0 { 6.5 } else { 4.5 }, kind) as u32;
        let riders = sailings * per;
        let cars = if kind.car_deck() > 0 { sailings * ((per as f32 * if towns > 0 { 0.22 } else { 0.1 }) as u32 + 2).min(kind.car_deck()) } else { 0 };
        let fares = riders as f32 * ports::FERRY_FARE + cars as f32 * ports::CAR_FERRY_FARE;
        Some(FerryEstimate { near: near as u32, towns, terminals, sailings, riders, cars, fares, upkeep: kind.upkeep_per_day() })
    }

    pub(super) fn ship_docked(&mut self, id: crate::ports::ShipId) {
        // [ferry-islands] A ferry alongside at the far terminal: riders and
        // loads for here off, those going back on.
        if let Some((port, Some(to))) = self.ports.ships.get(id).filter(|s| s.kind.is_ferry()).map(|s| (s.port, s.to)) {
            self.ferry_unload_freight(id, to);
            self.ferry_set_down(id, to);
            self.ferry_unload_cars(id, to);
            self.ferry_board(id, to, port);
            self.ferry_load_freight(id, to, port);
            self.ferry_load_cars(id, to, port);
        }
        let Some(ship) = self.ports.ships.get_mut(id) else { return };
        if ship.kind == ShipKind::Freighter {
            let port = ship.port;
            let cargo = std::mem::take(&mut ship.cargo);
            self.ports.stats.freight_landed_today += cargo.len() as u32;
            // [K34] [r8] Its boxes come off by the crane, one by one; what
            // it takes on is chosen now.
            self.boxes_ship_docked(id, port, &cargo);
            // [r19-port] (F12) It stays as long as the crane's work takes.
            if let Some(s) = self.ports.ships.get_mut(id) {
                s.dwell = ports::freighter_dwell(s.boxes_in + s.boxes_out);
            }
            for c in cargo {
                // Into a cargo hub on the quay, else a lorry (which waits in
                // a bay for its box to come off).
                self.unload_freight(port, c);
            }
        }
    }
}
