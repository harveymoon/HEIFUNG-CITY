//! [r31-people] What a chat with the mayor can lead to, and what a gift
//! eases.
//!
//! *Talk with actions* (PT31-27 (b), Harvey: "since the llm is talking for
//! the npc they can also choose actions to perform during the
//! conversation"). The citizen's model is offered a short list of actions
//! (`talk_offers`: take a cab, drive, walk or ride, go home, sit on a
//! bench, go somewhere named, call a friend, look for a job or a cheaper
//! home, spend a little of a gift), each with what it would mean now or why
//! it cannot be done. When the conversation leads there the model may pick
//! one (or refuse in character); the sim checks it again (`talk_act`:
//! possible, affordable) and carries it out through the normal trip and
//! decision code: a mode is a [`Nudge`] the mode choice honours for the trip
//! they are on (planned again from where they stand) or the next one;
//! going home, to a bench or a named place is `travel_to`; a friend's call
//! may become a meet-up as `plan_outings` makes them. The reason is kept as
//! a memory. Nothing is drawn from the world's dice.
//!
//! *Gifts* (PT31-27 (a): "it didnt register"). The gift went to the
//! household's purse, but the chat and the mood read the person's pocket
//! money (`Citizen::savings`), the rent against income (`rent_stress_days`,
//! a flow: money in the purse never eased it) and pocket debts. Now a gift
//! pays off the members' pocket debts, and the rest is a [`GiftCushion`]:
//! each day the rent's shortfall (the part over `RENT_STRESS_SHARE` of the
//! income) is drawn from it, and while it lasts the rent does not strain
//! them (no rent stress, no rent worry in the chat or the stress model).
//! The card shows the household's money and the cushion.

use super::*;
use crate::citizens::TripMode;
use crate::talk::{GiftCushion, Nudge, TalkAction, TalkOffer};

/// Clock minutes a mode a chat talked them into holds for the next trip.
pub const NUDGE_TTL: u64 = 180;
/// How far (m) a named place may be for "go to".
pub const GO_TO_REACH: f32 = 4000.0;
/// How far (m) a bench may be.
pub const BENCH_REACH: f32 = 900.0;
/// Days a gift eases the rent at most.
pub const CUSHION_DAYS: u64 = 30;
/// [r33-fixes] What a treat out "with some of the gift" takes off the
/// cushion (a meal or an evening out; paid at the place as usual).
pub const GIFT_TREAT: f32 = 40.0;
/// A better job pays at least this much more.
pub const BETTER_JOB: f32 = 1.1;
/// How far (m) from home a job looked for in a chat may be.
pub const JOB_REACH: f32 = 3000.0;

/// Where the person is, for what a chat can change now.
enum Now {
    /// At home, at work, visiting, sitting, standing about: free to go.
    Free,
    /// On foot or on a bike, going to `to` for `purpose`.
    OnTheWay(BuildingId, Purpose),
    /// On their way with nowhere fixed (a stroll), or to a stop.
    Strolling,
    /// In a car, on a bus or train, in the air, away: the words say where.
    Locked(&'static str),
}

impl World {
    fn talk_now(&self, id: CitizenId) -> Now {
        let Some(c) = self.citizens.get(id) else { return Now::Locked("not here") };
        if self.services.in_custody(id) {
            return Now::Locked("in custody");
        }
        if self.is_patient(id) {
            return Now::Locked("in hospital");
        }
        if c.to_car.is_some() || c.waiting_for_ride() {
            return Now::Locked("on my way to a ride");
        }
        match &c.activity {
            Activity::AtHome | Activity::Working | Activity::Visiting(_) | Activity::Idle | Activity::Sitting { .. } => Now::Free,
            Activity::Traveling { to: Some(t), purpose, .. } if !matches!(purpose, Purpose::ToStop | Purpose::Sit) && c.transit.is_none() => Now::OnTheWay(*t, *purpose),
            Activity::Traveling { .. } => Now::Strolling,
            Activity::Waiting { .. } => Now::Locked("waiting for my ride"),
            Activity::Driving { .. } => Now::Locked("driving"),
            Activity::Riding { .. } => Now::Locked("on the bus"),
            Activity::OnTrain { .. } => Now::Locked("on the train"),
            Activity::OnMetro { .. } => Now::Locked("on the metro"),
            Activity::Flying { .. } => Now::Locked("in the air"),
            Activity::Passenger { .. } => Now::Locked("in someone's car"),
            Activity::Arriving => Now::Locked("not in town yet"),
            _ => Now::Locked("busy"),
        }
    }

    /// The money they can spend: the household's purse (or their own) and
    /// their pocket.
    pub fn spendable_money(&self, id: CitizenId) -> f32 {
        let Some(c) = self.citizens.get(id) else { return 0.0 };
        let purse = c.household.and_then(|h| self.households.get(h)).map_or(0.0, |h| h.money);
        purse.max(0.0) + c.savings.max(0.0)
    }

    /// The trip a mode would be judged on: the one they are on, else home
    /// (or work, from home).
    fn talk_trip(&self, id: CitizenId) -> Option<(BuildingId, Purpose, bool)> {
        let c = self.citizens.get(id)?;
        if let Now::OnTheWay(t, p) = self.talk_now(id) {
            return Some((t, p, true));
        }
        match (c.home, c.work) {
            (Some(h), Some(w)) if c.inside == Some(h) => Some((w, Purpose::Work, false)),
            (Some(h), _) if c.inside != Some(h) => Some((h, Purpose::Home, false)),
            _ => None,
        }
    }

    /// Can `mode` be taken for the trip they are on (or their next one)?
    /// Ok: the words for it; Err: why not, in their words.
    fn talk_mode_check(&self, id: CitizenId, mode: TripMode) -> Result<String, String> {
        let c = self.citizens.get(id).ok_or("no such citizen")?;
        if let Now::Locked(w) = self.talk_now(id) {
            return Err(format!("I'm {w} right now"));
        }
        match mode {
            TripMode::Car if !c.owns_car => return Err("I don't own a car".into()),
            TripMode::Bike if !c.owns_bike => return Err("I don't own a bike".into()),
            _ => {}
        }
        let Some((target, purpose, now)) = self.talk_trip(id) else {
            return Ok(format!("{} next time I go somewhere", mode_phrase(mode)));
        };
        let to = self.building_entrance(target).or_else(|| self.building_lot(target).map(|l| l.center)).ok_or("nowhere to go")?;
        let from = match c.inside.and_then(|b| self.building_entrance(b)) {
            Some(p) => p,
            None => c.pos,
        };
        let q = super::trips::TripQuery { from, to, target, purpose, allow_transit: true, allow_car: true, allow_bike: true };
        let opts = self.mode_options(id, &q);
        let name = self.buildings.get(target).map_or_else(|| "there".to_string(), |b| b.name.clone());
        let Some(o) = opts.iter().find(|o| o.mode == mode) else {
            return Err(match mode {
                TripMode::Taxi => "no cab would come here (no cab company in reach)".to_string(),
                TripMode::Car => self.car_whereabouts(id).map_or_else(|| "the car isn't where I am".to_string(), |w| format!("the car is {w}")),
                TripMode::Bike => "my bike isn't here".to_string(),
                _ => format!("I can't {} to {name} from here", mode_phrase(mode)),
            });
        };
        if o.money > self.spendable_money(id) + 0.5 {
            return Err(format!("{} to {name} costs about ${:.0} and I can't afford it", mode_phrase(mode), o.money));
        }
        let cost = if o.money >= 0.5 { format!(", about ${:.0}", o.money) } else { String::new() };
        Ok(format!("{} to {name}{}{cost}", mode_phrase(mode), if now { " now" } else { " (the next trip)" }))
    }

    /// A park near by with a free seat, open now.
    fn bench_near(&self, id: CitizenId) -> Option<BuildingId> {
        let c = self.citizens.get(id)?;
        let hour = self.clock.hour() as u8;
        let mut best: Option<(f32, BuildingId)> = None;
        for (bid, b) in self.buildings.iter() {
            if b.land_use != LandUse::Park || !b.operating() || !b.serves_at(hour) || !self.park_open_for_visits(b.lot) || c.places.is_never(bid) {
                continue;
            }
            let Some(lot) = self.lots.get(b.lot) else { continue };
            let d = lot.center.distance(c.pos);
            if d > BENCH_REACH || best.is_some_and(|(x, _)| d >= x) {
                continue;
            }
            let (total, held) = self.seats_in(b.lot);
            if total == 0 || held < total {
                best = Some((d, bid));
            }
        }
        best.map(|(_, b)| b)
    }

    /// The place called `name`, open now and in reach.
    fn named_place(&self, id: CitizenId, name: &str) -> Result<BuildingId, String> {
        let c = self.citizens.get(id).ok_or("no such citizen")?;
        let want = name.trim().to_ascii_lowercase();
        if want.len() < 3 {
            return Err("where?".into());
        }
        let hour = self.clock.hour() as u8;
        let mut found: Vec<(u8, f32, BuildingId)> = Vec::new();
        for (bid, b) in self.buildings.iter() {
            let n = b.name.to_ascii_lowercase();
            let rank = if n == want {
                0
            } else if n.contains(&want) || want.contains(&n) {
                1
            } else {
                continue;
            };
            let d = self.building_lot(bid).map_or(f32::INFINITY, |l| l.center.distance(c.pos));
            found.push((rank, d, bid));
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        let Some(&(_, d, bid)) = found.first() else { return Err(format!("I don't know any {name}")) };
        let b = &self.buildings[bid];
        if !b.operating() {
            return Err(format!("{} isn't open yet", b.name));
        }
        if matches!(b.land_use, LandUse::Residential | LandUse::Industrial) && c.home != Some(bid) {
            return Err(format!("{} is not a place I can just walk into", b.name));
        }
        if !b.serves_at(hour) || b.business().is_some_and(|z| z.closed) {
            return Err(format!("{} is closed now", b.name));
        }
        if b.land_use == LandUse::Park && !self.park_open_for_visits(b.lot) {
            return Err(format!("{} is no place to be right now", b.name));
        }
        if d > GO_TO_REACH {
            return Err(format!("{} is {:.1} km away, too far", b.name, d / 1000.0));
        }
        if c.inside == Some(bid) {
            return Err(format!("I'm already at {}", b.name));
        }
        Ok(bid)
    }

    /// The closest friend (partner first), and whether both are free to
    /// meet at a place they both like now.
    fn friend_to_call(&self, id: CitizenId) -> Option<CitizenId> {
        let circle = self.social.circles.get(&id)?;
        let mut fr: Vec<(u8, f32, CitizenId)> = circle.ties.iter().filter(|t| t.bond().is_friendly() && self.citizens.contains_key(t.who)).map(|t| (t.bond().rank(), -t.affinity, t.who)).collect();
        fr.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        fr.first().map(|f| f.2)
    }

    /// An open job paying `BETTER_JOB` more than now (any, out of work),
    /// within `JOB_REACH` of home, nearest first.
    fn better_job(&self, id: CitizenId) -> Option<BuildingId> {
        let c = self.citizens.get(id)?;
        let home = c.home.and_then(|h| self.building_lot(h)).map(|l| l.center).unwrap_or(c.pos);
        let wage = c.work.and_then(|w| self.buildings.get(w)).map_or(0.0, |b| b.wage());
        let reserved = self.megablock_reserved();
        self.buildings
            .iter()
            .filter(|(bid, b)| b.operating() && b.free_jobs() > 0 && !b.business().is_some_and(|z| z.closed) && !reserved.contains(bid) && Some(*bid) != c.work)
            .filter(|(_, b)| b.wage() >= wage * BETTER_JOB)
            .filter_map(|(bid, b)| Some((self.lots.get(b.lot)?.center.distance(home), bid)))
            .filter(|(d, _)| *d <= JOB_REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, b)| b)
    }

    /// What the citizen could do now if a chat led there, each with its
    /// words or why not (for the chat's prompt and the API).
    pub fn talk_offers(&self, id: CitizenId) -> Vec<TalkOffer> {
        let Some(c) = self.citizens.get(id) else { return Vec::new() };
        let mut out = Vec::new();
        let mut push = |action: TalkAction, r: Result<String, String>| {
            let (words, why_not) = match r {
                Ok(w) => (w, None),
                Err(e) => (String::new(), Some(e)),
            };
            out.push(TalkOffer { action, words, why_not });
        };
        push(TalkAction::Taxi, self.talk_mode_check(id, TripMode::Taxi));
        push(TalkAction::Drive, self.talk_mode_check(id, TripMode::Car));
        push(TalkAction::Walk, self.talk_mode_check(id, TripMode::Walk));
        push(TalkAction::Ride, self.talk_mode_check(id, TripMode::Bike));
        let locked = match self.talk_now(id) {
            Now::Locked(w) => Some(format!("I'm {w} right now")),
            _ => None,
        };
        let home = c.home.and_then(|h| self.buildings.get(h)).map(|b| b.name.clone());
        push(
            TalkAction::GoHome,
            match (&locked, &home) {
                (Some(l), _) => Err(l.clone()),
                (_, None) => Err("I have no home to go to".into()),
                (_, Some(_)) if c.inside == c.home => Err("I'm at home".into()),
                (_, Some(h)) => Ok(format!("head home to {h} now")),
            },
        );
        push(
            TalkAction::Bench,
            match &locked {
                Some(l) => Err(l.clone()),
                None => self.bench_near(id).map(|p| format!("sit on a bench in {} near by", self.buildings[p].name)).ok_or_else(|| "no open park with a free bench near by".to_string()),
            },
        );
        push(TalkAction::GoTo(String::new()), match &locked {
            Some(l) => Err(l.clone()),
            None => Ok("go to a place by its name (open now, within a few km)".into()),
        });
        push(
            TalkAction::CallFriend,
            self.friend_to_call(id).map(|f| format!("call {} (and meet up if you are both free)", self.citizens[f].name)).ok_or_else(|| "no friend to call".to_string()),
        );
        push(
            TalkAction::LookForJob,
            if !c.can_work() || c.stage() != crate::citizens::LifeStage::Adult {
                Err("I'm not looking for work".into())
            } else {
                match self.better_job(id) {
                    Some(j) => Ok(format!("{} at {} (${:.0} a day)", if c.work.is_some() { "take a better-paid job" } else { "take a job" }, self.buildings[j].name, self.buildings[j].wage())),
                    None => Err(if c.work.is_some() { "nothing better-paid is open near home".into() } else { "no job open near home".into() }),
                }
            },
        );
        push(
            TalkAction::CheaperHome,
            match (c.household, c.home) {
                (Some(_), Some(h)) => Ok(format!("look for a cheaper home than {} (rent ${:.0} a day)", self.buildings.get(h).map_or("this one", |b| b.name.as_str()), self.buildings.get(h).map_or(0.0, |b| b.rent))),
                _ => Err("I have no home to swap".into()),
            },
        );
        let gift = c.household.map(|h| self.cushion_left(h)).filter(|l| *l > 1.0);
        push(
            TalkAction::UseGift,
            match (gift, &locked) {
                (None, _) => Err("no gift to spend".into()),
                (_, Some(l)) => Err(l.clone()),
                (Some(left), None) => Ok(format!("spend a little of the city's gift (${left:.0} left) on a treat out")),
            },
        );
        out
    }

    /// Carry out `action` for `id`, chosen in a chat for `reason`. Checked
    /// again here (possible, affordable); Ok: what they did, in words;
    /// Err: why they could not. Either way a memory keeps it.
    pub fn talk_act(&mut self, id: CitizenId, action: &TalkAction, reason: &str) -> Result<String, String> {
        if !self.citizens.contains_key(id) {
            return Err("no such citizen".into());
        }
        let r = self.talk_act_inner(id, action);
        let tick = self.clock.tick;
        let why = if reason.trim().is_empty() { String::new() } else { format!(" ({})", reason.trim().trim_end_matches('.')) };
        match &r {
            Ok(done) => {
                self.talk_effects.acted += 1;
                let c = &mut self.citizens[id];
                c.remember(tick, format!("Talked with the mayor and {}{why}.", lower_first(done.trim_end_matches('.'))));
                c.thought = format!("{}. The mayor's idea.", done.trim_end_matches('.'));
                self.events.push(SimEvent::NewThought(id));
            }
            Err(e) => {
                self.talk_effects.refused += 1;
                self.citizens[id].remember(tick, format!("Told the mayor I'd {}, but couldn't: {}.", action_phrase(action), e.trim_end_matches('.')));
            }
        }
        r
    }

    fn talk_act_inner(&mut self, id: CitizenId, action: &TalkAction) -> Result<String, String> {
        let tick = self.clock.tick;
        let mode_of = |a: &TalkAction| match a {
            TalkAction::Taxi => Some(TripMode::Taxi),
            TalkAction::Drive => Some(TripMode::Car),
            TalkAction::Walk => Some(TripMode::Walk),
            TalkAction::Ride => Some(TripMode::Bike),
            _ => None,
        };
        if let Some(mode) = mode_of(action) {
            self.talk_mode_check(id, mode)?;
            self.talk_effects.nudges.insert(id, Nudge { mode, until: tick + NUDGE_TTL });
            if let Now::OnTheWay(target, purpose) = self.talk_now(id) {
                // Planned again from where they stand, by the normal mode
                // choice, which takes the nudged mode first.
                self.travel_to(id, Some(target), purpose);
                let name = self.buildings.get(target).map_or_else(String::new, |b| b.name.clone());
                let took = self.talk_effects.nudges.get(&id).is_none();
                return Ok(if took { format!("{} to {name} instead", past_phrase(mode)) } else { format!("will {} next time", mode_phrase(mode)) });
            }
            return Ok(format!("will {} next time I go out", mode_phrase(mode)));
        }
        let locked = match self.talk_now(id) {
            Now::Locked(w) => Some(format!("I'm {w} right now")),
            _ => None,
        };
        match action {
            TalkAction::GoHome => {
                if let Some(l) = locked {
                    return Err(l);
                }
                let c = &self.citizens[id];
                let Some(h) = c.home else { return Err("I have no home to go to".into()) };
                if c.inside == Some(h) {
                    return Err("I'm at home".into());
                }
                let at_work = matches!(c.activity, Activity::Working);
                self.travel_to(id, Some(h), Purpose::Home);
                if !self.citizens[id].activity.is_traveling() && self.citizens[id].inside != Some(h) && !matches!(self.citizens[id].activity, Activity::Driving { .. }) {
                    return Err("I couldn't find a way home from here".into());
                }
                let name = self.buildings.get(h).map_or_else(String::new, |b| b.name.clone());
                Ok(if at_work { format!("Left work early for home ({name})") } else { format!("Headed home to {name}") })
            }
            TalkAction::Bench => {
                if let Some(l) = locked {
                    return Err(l);
                }
                let park = self.bench_near(id).ok_or("no open park with a free bench near by")?;
                self.travel_to(id, Some(park), Purpose::Visit(LandUse::Park));
                if !self.citizens[id].activity.is_traveling() && self.citizens[id].inside != Some(park) {
                    return Err("I couldn't get to the park from here".into());
                }
                Ok(format!("Went to sit on a bench in {}", self.buildings[park].name))
            }
            TalkAction::GoTo(name) => {
                if let Some(l) = locked {
                    return Err(l);
                }
                let b = self.named_place(id, name)?;
                let lu = self.buildings[b].land_use;
                let purpose = if self.citizens[id].home == Some(b) { Purpose::Home } else { Purpose::Visit(lu) };
                self.travel_to(id, Some(b), purpose);
                if !self.citizens[id].activity.is_traveling() && self.citizens[id].inside != Some(b) && !matches!(self.citizens[id].activity, Activity::Driving { .. }) {
                    return Err(format!("I couldn't find a way to {}", self.buildings[b].name));
                }
                Ok(format!("Set off for {}", self.buildings[b].name))
            }
            TalkAction::CallFriend => {
                let f = self.friend_to_call(id).ok_or("I have no friend to call")?;
                let (na, nb) = (self.citizens[id].name.clone(), self.citizens[f].name.clone());
                for (a, b) in [(id, f), (f, id)] {
                    if let Some(t) = self.social.circles.get_mut(&a).and_then(|c| c.ties.iter_mut().find(|t| t.who == b)) {
                        t.familiarity = (t.familiarity + 0.05).min(1.0);
                        t.last = tick;
                    }
                    let c = &mut self.citizens[a];
                    c.mood = (c.mood + 0.04).min(1.0);
                }
                // Meet up, as friends do (`plan_outings`), when both are free.
                let free = locked.is_none() && !matches!(self.talk_now(id), Now::OnTheWay(..)) && self.free_for_outing(f);
                if let Some((place, lu)) = free.then(|| self.shared_place(id, f)).flatten() {
                    let pname = self.buildings.get(place).map(|x| x.name.clone()).unwrap_or_default();
                    self.travel_to(id, Some(place), Purpose::Visit(lu));
                    self.travel_to(f, Some(place), Purpose::Visit(lu));
                    self.citizens[f].thought = format!("Meeting {na} at {pname}.");
                    self.citizens[f].remember(tick, format!("{na} called. We're meeting at {pname}."));
                    self.social.today.meetups += 1;
                    return Ok(format!("Called {nb}; we're meeting at {pname}"));
                }
                self.citizens[f].remember(tick, format!("{na} called for a chat."));
                Ok(format!("Called {nb} for a chat"))
            }
            TalkAction::LookForJob => {
                let c = &self.citizens[id];
                if !c.can_work() || c.stage() != crate::citizens::LifeStage::Adult {
                    return Err("I'm not looking for work".into());
                }
                let old = c.work;
                let job = self.better_job(id).ok_or(if old.is_some() { "nothing better-paid is open near home" } else { "no job open near home" })?;
                if let Some(w) = old {
                    self.leave_job_for_another(id, w);
                }
                self.assign_job(id, job);
                let name = self.buildings[job].name.clone();
                Ok(match old.and_then(|w| self.buildings.get(w)) {
                    Some(o) => format!("Left {} for a better-paid job at {name}", o.name),
                    None => format!("Took a job at {name}"),
                })
            }
            TalkAction::CheaperHome => {
                let c = &self.citizens[id];
                let (Some(hid), Some(home)) = (c.household, c.home) else { return Err("I have no home to swap".into()) };
                if self.households.get(hid).is_some_and(|h| h.moved_day == self.clock.day()) {
                    return Err("we only just moved".into());
                }
                let rent = self.buildings.get(home).map_or(0.0, |b| b.rent);
                let income = self.household_income(hid);
                let kids = self.has_children(hid);
                let b = self.choose_home(income, Some((home, rent)), kids).filter(|b| *b != home).ok_or("nothing cheaper is free that would suit us")?;
                self.move_household(hid, b, "Found a cheaper place at {}, after a word with the mayor.");
                let name = self.buildings.get(b).map_or_else(String::new, |x| x.name.clone());
                Ok(format!("Found a cheaper home at {name} (rent ${:.0} a day, was ${rent:.0})", self.buildings.get(b).map_or(0.0, |x| x.rent)))
            }
            TalkAction::UseGift => {
                if let Some(l) = locked {
                    return Err(l);
                }
                let hid = self.citizens[id].household.ok_or("no gift to spend")?;
                let left = self.cushion_left(hid);
                if left <= 1.0 {
                    return Err("no gift to spend".into());
                }
                // A treat out by the normal choice of place: a venue open
                // now, else a meal; what it costs is paid there as usual.
                let hour = self.clock.hour() as u8;
                let venue = self.buildings.values().any(|b| b.land_use == LandUse::Entertainment && b.serves_at(hour) && b.operating());
                let intent = if venue { Intent::Visit(LandUse::Entertainment) } else { Intent::Shop(Resource::BakedGoods) };
                self.apply_decision(id, Decision { intent, thought: String::new(), memory: None });
                if !self.citizens[id].activity.is_traveling() {
                    return Err("nowhere open for a treat right now".into());
                }
                // [r33-fixes] (r31 review (l)) The treat comes out of the
                // gift: less of it is left to carry the rent.
                if let Some(g) = self.talk_effects.cushions.get_mut(&hid) {
                    g.left = (left - GIFT_TREAT).max(0.0);
                }
                Ok(if venue { "Went out for a treat with some of the gift".to_string() } else { "Went for a good meal with some of the gift".to_string() })
            }
            TalkAction::Taxi | TalkAction::Drive | TalkAction::Walk | TalkAction::Ride => unreachable!("modes are handled above"),
        }
    }

    /// [r33-fixes] (r31 review (j)) Someone leaving job `w` for another,
    /// by the lay-off path: off its staff list (its wage bill and job slot
    /// no longer count them), out of work (`lay_off`), their post given up
    /// and the old place's posts dealt again; someone at work there walks
    /// out now instead of staying on to the end of the shift.
    fn leave_job_for_another(&mut self, id: CitizenId, w: BuildingId) {
        if let Some(b) = self.buildings.get_mut(w) {
            b.workers.retain(|x| *x != id);
        }
        self.lay_off(id, None);
        self.citizens[id].role = None;
        self.staff_roles_of(w);
        if self.citizens[id].inside == Some(w) && matches!(self.citizens[id].activity, Activity::Working) {
            let out = self.leave_building(id);
            let tick = self.clock.tick;
            let c = &mut self.citizens[id];
            if let Some(p) = out {
                c.pos = p;
                c.prev_pos = p;
            }
            c.activity = Activity::Idle;
            c.next_decision_tick = tick + 1;
        }
    }

    /// [r31-people] The mode choice (`choose_mode`) takes a mode a chat
    /// talked them into first, when it is among the ways to go: it is
    /// used up then, and forgotten once stale.
    pub(in crate::world) fn apply_nudge(&mut self, id: CitizenId, options: &mut Vec<super::trips::ModeOption>) {
        let Some(n) = self.talk_effects.nudges.get(&id).copied() else { return };
        if self.clock.tick > n.until {
            self.talk_effects.nudges.remove(&id);
            return;
        }
        if let Some(i) = options.iter().position(|o| o.mode == n.mode) {
            let o = options.remove(i);
            options.insert(0, o);
            self.talk_effects.nudges.remove(&id);
        }
    }

    // ── gifts ───────────────────────────────────────────────────────────────

    /// [r31-people] A gift's lasting part: the members' pocket debts paid
    /// from it, the rest a cushion for the rent; the rent strain lifted now
    /// if the cushion covers today's shortfall.
    pub(in crate::world) fn gift_eases(&mut self, hid: crate::citizens::HouseholdId, amount: f32) {
        let Some(hh) = self.households.get(hid) else { return };
        let members = hh.members.clone();
        let purse = crate::bank::Account::Household(hid);
        let mut left = amount;
        for &m in &members {
            let debt = self.citizens.get(m).map_or(0.0, |c| -c.savings);
            if debt > 0.0 && left > 0.0 {
                let pay = debt.min(left);
                self.transfer(purse, crate::bank::Account::Person(m), pay, crate::bank::Kind::Pocket);
                left -= pay;
            }
        }
        let day = self.clock.day();
        let g = self.talk_effects.cushions.entry(hid).or_insert(GiftCushion { left: 0.0, given: 0.0, day, until_day: day });
        g.left += left;
        g.given += amount;
        g.day = day;
        g.until_day = day + CUSHION_DAYS;
        let shortfall = self.rent_shortfall(hid);
        if self.talk_effects.cushions[&hid].left >= shortfall {
            if let Some(hh) = self.households.get_mut(hid) {
                hh.rent_stress_days = 0;
            }
            for m in members {
                if let Some(c) = self.citizens.get_mut(m) {
                    c.rent_stress_days = 0;
                }
            }
        }
    }

    /// The day's rent over `RENT_STRESS_SHARE` of the household's income.
    pub fn rent_shortfall(&self, hid: crate::citizens::HouseholdId) -> f32 {
        let Some(hh) = self.households.get(hid) else { return 0.0 };
        let rent = hh.home.and_then(|h| self.buildings.get(h)).map_or(0.0, |b| b.rent);
        (rent - self.household_income(hid) * super::trips::RENT_STRESS_SHARE).max(0.0)
    }

    /// [r31-people] At the household's day: a rent that strains them is
    /// eased while a gift lasts (the shortfall drawn from it). True: not
    /// strained today after all.
    pub(in crate::world) fn gift_covers_rent(&mut self, hid: crate::citizens::HouseholdId, shortfall: f32) -> bool {
        let day = self.clock.day();
        let left = self.cushion_left(hid);
        let Some(g) = self.talk_effects.cushions.get_mut(&hid) else { return false };
        g.left = left;
        if day > g.until_day || g.left < shortfall.max(0.01) {
            self.talk_effects.cushions.remove(&hid);
            return false;
        }
        g.left -= shortfall;
        true
    }

    /// [r31-people] Days a household's gift still eases the rent, and what
    /// is left of it.
    pub fn gift_cushion(&self, hid: crate::citizens::HouseholdId) -> Option<(f32, u64)> {
        let g = self.talk_effects.cushions.get(&hid)?;
        let day = self.clock.day();
        let left = self.cushion_left(hid);
        if day > g.until_day || left <= 1.0 {
            return None;
        }
        let short = self.rent_shortfall(hid);
        let days = if short > 0.01 { ((left / short) as u64).min(g.until_day - day) } else { g.until_day - day };
        Some((left, days))
    }

    /// [r33-fixes] (r31 review (l)) What is left of a household's gift: the
    /// cushion, but never more than the money in the purse (the gift sits
    /// in the purse, and what the household spent of it is gone).
    pub fn cushion_left(&self, hid: crate::citizens::HouseholdId) -> f32 {
        let Some(g) = self.talk_effects.cushions.get(&hid) else { return 0.0 };
        let money = self.households.get(hid).map_or(0.0, |h| h.money);
        g.left.min(money.max(0.0))
    }
}

fn mode_phrase(m: TripMode) -> &'static str {
    match m {
        TripMode::Taxi => "take a cab",
        TripMode::Car => "drive",
        TripMode::Walk => "walk",
        TripMode::Bike => "ride my bike",
        _ => "go",
    }
}

fn past_phrase(m: TripMode) -> &'static str {
    match m {
        TripMode::Taxi => "Hailed a cab",
        TripMode::Car => "Drove",
        TripMode::Walk => "Walked",
        TripMode::Bike => "Rode my bike",
        _ => "Went",
    }
}

/// "take a cab", "head home", for a refusal's memory.
pub fn action_phrase(a: &TalkAction) -> String {
    match a {
        TalkAction::Taxi => "take a cab".into(),
        TalkAction::Drive => "drive".into(),
        TalkAction::Walk => "walk".into(),
        TalkAction::Ride => "ride my bike".into(),
        TalkAction::GoHome => "head home".into(),
        TalkAction::Bench => "sit on a bench".into(),
        TalkAction::GoTo(n) => format!("go to {n}"),
        TalkAction::CallFriend => "call a friend".into(),
        TalkAction::LookForJob => "look for a job".into(),
        TalkAction::CheaperHome => "look for a cheaper home".into(),
        TalkAction::UseGift => "spend some of the gift".into(),
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
