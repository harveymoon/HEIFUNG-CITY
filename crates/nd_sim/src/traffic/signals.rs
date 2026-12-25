//! Traffic signals: phases, greens stretched by demand, protected arrows.

use super::*;

/// What a signal knows about one approach of its junction.
#[derive(Clone, Debug, Default)]
pub struct SignalDemand {
    /// Someone at (or near) the stop line.
    pub any: Vec<bool>,
    /// Left turners near the stop line.
    pub left_queue: Vec<u8>,
    /// A left turner at the head of its lane has waited `LEFT_STARVED`.
    pub left_starved: Vec<bool>,
    /// The approach has a left-only lane.
    pub dedicated: Vec<bool>,
    /// The left turner at the head has been yielding to oncoming traffic.
    pub left_yielding: Vec<bool>,
    /// [fourth fix pass] Riders the approach's detector loop counts
    /// (`PedTraffic::bikes`): a queue at the stop line, or riding up to it.
    pub bikes: Vec<u16>,
}

impl SignalDemand {
    /// Nobody yet, at a junction of `n` approaches.
    pub(super) fn clear(&mut self, n: usize) {
        for v in [&mut self.any, &mut self.left_starved, &mut self.dedicated, &mut self.left_yielding] {
            v.clear();
            v.resize(n, false);
        }
        self.left_queue.clear();
        self.left_queue.resize(n, 0);
        self.bikes.clear();
        self.bikes.resize(n, 0);
    }
}

/// [fourth fix pass] How long a green must run to let a queue of `riders`
/// leave one stop line: the first rider's start, then `BIKE_FLOW` riders a
/// second (about 2,000 bikes an hour of green per bike lane, two abreast;
/// research note section 4), at most `MAX_GREEN`.
pub fn bike_green(riders: u16) -> f32 {
    (BIKE_START_S + riders as f32 / BIKE_FLOW).min(MAX_GREEN)
}

/// Whether a junction gets signals by default from its shape: three
/// two-way streets or four streets of any kind, with at least two phases
/// to run.
pub fn default_signalized(approaches: usize, two_way: usize, phases: usize) -> bool {
    ((approaches >= 3 && two_way >= 3) || approaches >= 4) && phases >= 2
}

impl LaneNetwork {
    /// The light every connector shows, as its junction stands now: after
    /// the lanes are built and when a junction gains or loses its signals.
    pub(super) fn apply_signals(&mut self) {
        self.show_lights(false, 0.0);
    }

    /// Show the lights, and run the clock since each went red on by `dt`.
    /// `signalized`: only at the junctions with signals. [r38-traffic] The
    /// others' connectors are green and stay so, so a physics step goes by
    /// them (it wrote every connector's light, and went over every lane in
    /// the city for the clock).
    fn show_lights(&mut self, signalized: bool, dt: f32) {
        for inter in self.intersections.iter().filter(|i| i.signalized || !signalized) {
            let group = inter.phases.get(inter.phase);
            for &(lane, approach) in &inter.connectors {
                let mine = group.is_some_and(|g| g.contains(&approach));
                let turn = self.lanes[lane as usize].turn;
                let open = if inter.timer < inter.arrow {
                    // Protected arrow: left turns only.
                    turn < 0
                } else {
                    // [r29-cycling] A leading walk interval: with walkers
                    // waiting at the crosswalk over the way out (its walk
                    // light comes on with this green), a turn out over it
                    // waits `LEADING_WALK_S` into the green, so the walkers
                    // are out on the crosswalk, and seen, before the turners
                    // come (NYC, FHWA: 13% fewer walker crashes; research
                    // note section 7). Other turns go with the green.
                    let led = turn != 0
                        && inter.lpi != 0
                        && self.lanes[lane as usize].next.first().and_then(|&o| match self.lanes[o as usize].kind {
                            LaneKind::Road { segment, .. } => inter.arms.iter().position(|&s| s == segment),
                            _ => None,
                        }).is_some_and(|out| out < 64 && inter.lpi & (1 << out) != 0 && !group.is_some_and(|g| g.contains(&out)));
                    inter.timer < inter.green_end() && (!led || inter.timer >= inter.arrow + LEADING_WALK_S)
                };
                let lane = &mut self.lanes[lane as usize];
                lane.green = !inter.signalized || (mine && open);
                lane.red_for = if lane.green { 0.0 } else { lane.red_for + dt };
            }
        }
    }

    /// Fixed-cycle signal step (no knowledge of traffic).
    #[cfg(test)]
    pub(super) fn update_signals(&mut self, dt: f32) {
        self.step_signals(dt, None);
    }

    /// Advance the signals. With `demand` (per intersection, per approach:
    /// is anyone waiting at the stop line?) they are actuated: a green with
    /// nobody left to serve is cut short after `MIN_GREEN` when another
    /// approach is waiting, a green is held while only its own approach
    /// wants it, and phases nobody waits for are skipped. Without demand
    /// anywhere the plain fixed cycle runs.
    ///
    /// [fourth fix pass] Riders are demand like cars (`SignalDemand::bikes`,
    /// a detector loop's count, as Copenhagen's and Montreal's bike
    /// detectors call and extend a green): a green is not cut short while
    /// its riders still leave, and while another phase waits it runs on past
    /// its set length for as long as its bike queue needs to clear
    /// (`bike_green`, at most `MAX_GREEN`). Before, only cars held a green:
    /// a junction with 100-150 riders queued and few cars cut every green to
    /// `MIN_GREEN`, a cycle of four ticks, and riders saw one green tick in
    /// four (the big city's (168,25), DC2's (159,155)). The one signal rule.
    pub(super) fn step_signals(&mut self, dt: f32, demand: Option<&[SignalDemand]>) {
        for (k, inter) in self.intersections.iter_mut().enumerate() {
            if !inter.signalized || inter.phases.is_empty() {
                continue;
            }
            inter.timer += dt;
            let d = demand.and_then(|d| d.get(k)).filter(|d| d.any.len() >= inter.approaches);
            if let Some(d) = d {
                let wants = |g: &Vec<usize>| g.iter().any(|&ap| d.any[ap]);
                let mine = wants(&inter.phases[inter.phase]);
                let others = inter.phases.iter().enumerate().any(|(k, g)| k != inter.phase && wants(g));
                // The arrow ends early once nobody is left to turn.
                if inter.timer < inter.arrow && inter.timer >= ARROW_MIN && inter.phases[inter.phase].iter().all(|&ap| d.left_queue[ap] == 0) {
                    inter.arrow = inter.timer;
                }
                let green_end = inter.green_end();
                // A left turner starving in an endless oncoming stream: end
                // this green so the next one can open with an arrow.
                let starving = inter.phases[inter.phase].iter().any(|&ap| d.left_starved[ap]);
                // The longest bike queue this green serves, and the green it
                // needs (never less than the set green).
                let bikes = inter.phases[inter.phase].iter().map(|&ap| d.bikes.get(ap).copied().unwrap_or(0)).max().unwrap_or(0);
                let needed = bike_green(bikes).max(inter.green());
                if inter.timer >= inter.arrow && inter.timer < green_end {
                    if inter.timer >= inter.arrow + MIN_GREEN && ((!mine && others) || starving) {
                        inter.timer = green_end;
                    } else if mine && !others && inter.timer > green_end - 1.0 {
                        inter.timer = green_end - 1.0;
                    } else if others && bikes > 0 && inter.timer > green_end - 1.0 && inter.green() + inter.ext < needed {
                        // Riders still leaving: the green runs on.
                        inter.ext = (inter.ext + dt).min(needed - inter.green());
                    }
                }
            }
            if inter.timer >= inter.green_end() + CLEARANCE_SECONDS {
                inter.timer = 0.0;
                inter.ext = 0.0;
                let n = inter.phases.len();
                let mut next = (inter.phase + 1) % n;
                if let Some(d) = d {
                    if let Some(step) = (1..=n).find(|&st| inter.phases[(inter.phase + st) % n].iter().any(|&ap| d.any[ap])) {
                        next = (inter.phase + step) % n;
                    }
                }
                inter.phase = next;
                // A protected left where opposed lefts queue in a lane of
                // their own, or a left turner has waited too long.
                let g = &inter.phases[next];
                // [tools] The player may have the arrow always or never.
                inter.arrow = match (inter.arrow_mode, d) {
                    (crate::junctions::LeftArrow::Never, _) => 0.0,
                    (crate::junctions::LeftArrow::Always, _) if g.len() > 1 => inter.arrow_len,
                    (crate::junctions::LeftArrow::Auto, Some(d)) if g.len() > 1 && g.iter().any(|&ap| (d.dedicated[ap] && d.left_queue[ap] >= 3 && d.left_yielding[ap]) || d.left_starved[ap]) => inter.arrow_len,
                    _ => 0.0,
                };
            }
        }
        self.show_lights(true, dt);
    }
}

impl Traffic {
    /// A left turn on a shared green yields to oncoming traffic going
    /// straight or right: vehicles in the junction from the opposite
    /// approach, or about to enter it at speed. Opposing left turns pass
    /// each other and do not yield.
    pub(super) fn oncoming(&self, inter: &Intersection, approach: usize) -> bool {
        let Some(opp) = inter.opposite.get(approach).copied().flatten() else { return false };
        let lanes = &self.net.lanes;
        // A wreck standing in the junction is not oncoming traffic.
        let in_junction = inter.connectors.iter().any(|&(lid, ap)| ap == opp && lanes[lid as usize].turn >= 0 && lanes[lid as usize].cars.iter().any(|&c| !self.cars[c].crashed()));
        in_junction
            || inter.incoming.iter().any(|&(lid, ap)| {
                let lane = &lanes[lid as usize];
                ap == opp
                    && lane.cars.last().is_some_and(|&h| {
                        let c = &self.cars[h];
                        let through = c.route.get(c.idx + 1).is_some_and(|&n| {
                            let nl = &lanes[n as usize];
                            nl.is_connector() && nl.green && nl.turn >= 0
                        });
                        through && c.v > 1.0 && lane.length - c.s < 25.0
                    })
            })
    }

    /// Per signalized intersection and approach: is a car waiting at (or
    /// close to) the stop line? Into `demand`, kept from one physics step to
    /// the next of a tick (its lists were asked for anew in each of them).
    pub(super) fn signal_demand(&self, demand: &mut Vec<SignalDemand>) {
        demand.resize_with(self.net.intersections.len(), Default::default);
        for (k, (inter, d)) in self.net.intersections.iter().zip(demand).enumerate().filter(|(_, (i, _))| i.signalized) {
            let n = inter.approaches;
            d.clear(n);
            // [fourth fix pass] The riders at each stop line.
            if let Some(b) = self.peds.bikes.get(k) {
                for (ap, &x) in b.iter().enumerate().take(n) {
                    d.bikes[ap] = x;
                    d.any[ap] |= x > 0;
                }
            }
            for &(lid, ap) in &inter.incoming {
                let lane = &self.net.lanes[lid as usize];
                if lane.arrows == LEFT {
                    d.dedicated[ap] = true;
                }
                if lane.cars.last().is_some_and(|&c| self.cars[c].s > lane.length - DEMAND_REACH) {
                    d.any[ap] = true;
                }
                // Left turners count only behind a head that could
                // actually go: an arrow is wasted on a full exit.
                let head_can_turn = lane.cars.last().is_some_and(|&h| {
                    let car = &self.cars[h];
                    self.next_turn(car) == Some(-1) && match (car.route.get(car.idx + 1), car.route.get(car.idx + 2)) {
                        (Some(&conn), Some(&exit)) => !self.exit_blocked(&self.net.lanes[conn as usize], exit, true, car),
                        _ => false,
                    }
                });
                if head_can_turn {
                    for (k, &c) in lane.cars.iter().enumerate().rev() {
                        let car = &self.cars[c];
                        if car.s < lane.length - DEMAND_REACH {
                            break;
                        }
                        if self.next_turn(car) == Some(-1) {
                            d.left_queue[ap] = d.left_queue[ap].saturating_add(1);
                            if k + 1 == lane.cars.len() {
                                d.left_starved[ap] |= car.yielded > LEFT_STARVED;
                                d.left_yielding[ap] |= car.yielded > LEFT_YIELDING;
                            }
                        }
                    }
                }
            }
        }
    }
}
