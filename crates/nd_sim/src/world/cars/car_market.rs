//! [carlife] Cars coming and going: bought, delivered, sold, emigrating.

use super::*;
use crate::vehicle::VehicleClass;

/// [carlife] Cars a dealer's forecourt holds, the gap between them (m),
/// the days used stock stands before it goes to the trade out of town, the
/// hours its drivers work and the cars they fetch an hour.
pub(in crate::world) const FORECOURT_CARS: u16 = 12;
const FORECOURT_PITCH: f32 = 3.2;
const STOCK_DAYS: u64 = 3;
const DEALER_HOURS: (u64, u64) = (8, 19);
const FETCH_PER_HOUR: u32 = 3;
/// [carlife] Cars a dealer delivers an hour.
const DELIVER_PER_HOUR: u32 = 4;
/// [r26-movebugs] (PT31-24) The hours cars ordered from out of town are
/// driven in, the most an hour to one part of town (a square this many
/// metres on a side) and the fewest an hour across the city.
const ORDER_HOURS: (u64, u64) = (8, 20);
const ORDERS_PER_AREA: u32 = 4;
const ORDER_AREA: f32 = 400.0;
const ORDERS_PER_HOUR_MIN: usize = 4;
/// [carlife] Sold cars the trade out of town fetches when dealers cannot
/// keep up: an hour, one in `TRADE_SHARE` of those waiting (about 4 in 10
/// over a day), and at least `TRADE_PER_HOUR_MIN` across the city. [r39-cars]
/// It was 12 an hour whatever waited, and Harvey's DC2 sells 430 cars a day:
/// 2,228 sold cars stood in its lots, home spaces and curbs, up to 62 days,
/// and drivers hunted around them (1,343 on the big city).
const TRADE_SHARE: usize = 22;
const TRADE_PER_HOUR_MIN: usize = 12;

/// [r19-fix3] What a dealer pays for a used car: half its price, at most
/// 400 (as `World::sell_car` always paid).
pub(in crate::world) fn used_car_worth(model: VehicleModel) -> f32 {
    (model.price() * 0.5).min(400.0)
}

impl World {
    pub(in crate::world) fn new_car(&mut self, owner: CitizenId, model: VehicleModel, place: CarPlace, event: CarEvent) -> VehicleId {
        let color = self.rng.random_range(0..8u8);
        let vid = self.vehicles.cars.insert(OwnedCar { owner, model, place, color, since: self.clock.tick, spare: false, usual: false, dealer: None });
        self.vehicles.note(event);
        if let Some(c) = self.citizens.get_mut(owner) {
            c.car = Some(vid);
            c.owns_car = true;
            c.vehicle = Some(model);
        }
        vid
    }

    /// A car leaves the city for good: sold, scrapped or driven away.
    pub(in crate::world) fn drop_car(&mut self, vid: VehicleId, event: CarEvent) {
        self.vehicles.order_price.remove(&vid);
        if self.vehicles.cars.get(vid).and_then(|c| c.spot()).is_some() {
            self.unpark(vid);
        }
        let Some(car) = self.vehicles.cars.remove(vid) else { return };
        self.vehicles.note(event);
        if let Some(c) = self.citizens.get_mut(car.owner).filter(|c| c.car == Some(vid)) {
            c.car = None;
            c.owns_car = false;
            c.parked_at = None;
        }
    }

    /// A newcomer drives in from out of town with their car, to `home`.
    /// False when there is no road in; they come without it.
    pub(in crate::world) fn arrive_by_car(&mut self, id: CitizenId, model: VehicleModel, home: BuildingId) -> bool {
        let Some(lot) = self.building_lot(home) else { return false };
        let Some((ct_seg, ct_pt)) = lot.car_segment.map(|s| (s, lot.car_point)) else { return false };
        let Some((route, s0, s1)) = self.route_from_edge(ct_seg, ct_pt) else { return false };
        let color = self.rng.random_range(0..8u8);
        let car = self.traffic.spawn_car(id, None, route, s0, s1, color);
        let vid = self.new_car(id, model, CarPlace::Driving(car), CarEvent::ArrivedWithHousehold);
        let (pos, heading) = {
            let c = &mut self.traffic.cars[car];
            c.model = model;
            c.owned = Some(vid);
            (c.pos, c.heading)
        };
        let tick = self.clock.tick;
        let c = &mut self.citizens[id];
        c.pos = pos;
        c.prev_pos = pos;
        c.heading = heading;
        c.activity = Activity::Driving { car, to: Some(home), purpose: Purpose::Home };
        c.commute.mode = Some(TripMode::Car);
        c.commute.started = tick;
        c.commute.distance = pos.distance(ct_pt);
        true
    }

    /// The car dealer for a buyer at `p`: an open shop selling goods with a
    /// street in front (the gadget shops double as dealers), else any open
    /// shop. `None` when the town has none: cars come from out of town.
    pub(in crate::world) fn dealer_near(&self, p: Vec2) -> Option<BuildingId> {
        self.specialist_near(p, BusinessKind::CarDealer, CAR_DEALER_REACH).or_else(|| self.any_shop_near(p))
    }

    /// [economy] Where a bike is bought: a bike shop in reach, else as a
    /// car (a goods or gadget shop doubles).
    pub(in crate::world) fn bike_shop_near(&self, p: Vec2) -> Option<BuildingId> {
        self.specialist_near(p, BusinessKind::BikeShop, BIKE_SHOP_REACH).or_else(|| self.any_shop_near(p))
    }

    /// [economy] The nearest open business of `kind` with a street in
    /// front within `reach`.
    pub(super) fn specialist_near(&self, p: Vec2, kind: BusinessKind, reach: f32) -> Option<BuildingId> {
        self.buildings
            .iter()
            .filter(|(_, b)| b.operating() && b.business().is_some_and(|z| z.kind == kind && !z.closed))
            .filter_map(|(id, b)| self.lots.get(b.lot).filter(|l| l.car_access()).map(|l| (l.center.distance(p), id)))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }

    pub(super) fn any_shop_near(&self, p: Vec2) -> Option<BuildingId> {
        self.buildings
            .iter()
            .filter(|(_, b)| b.land_use == LandUse::Commercial && b.operating() && b.port.is_none() && b.business().is_some_and(|z| !z.closed && !b.is_parking()))
            .filter(|(id, _)| self.building_lot(*id).is_some_and(|l| l.car_access()))
            .filter_map(|(id, b)| {
                let goods = b.business().is_some_and(|z| z.sells(Resource::Goods) || z.sells(Resource::Electronics));
                self.lots.get(b.lot).map(|l| (l.center.distance(p) + if goods { 0.0 } else { 600.0 }, id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }

    /// Buy a car: at a dealer in town (it is delivered home from the
    /// forecourt), else from out of town (driven in from the map edge).
    /// Returns what was paid, or `None` when it could not be done. [ledger]
    /// Paid from the buyer's purse: the dealer's share to the dealer, the
    /// rest to the maker out of town.
    pub(in crate::world) fn buy_car(&mut self, id: CitizenId, model: VehicleModel, price: f32) -> Option<f32> {
        crate::prof_scope!("buy_car");
        let c = self.citizens.get(id)?;
        if c.car.is_some() {
            return None;
        }
        let home = c.home?;
        let at = self.building_entrance(home)?;
        let tick = self.clock.tick;
        // [carlife] At a dealer in town: a used car off its forecourt, or a
        // new one put there; either waits on the forecourt until the
        // dealer's driver delivers it (a few an hour, `hourly_vehicles`).
        // With the forecourt full it comes from out of town.
        if let Some(dealer) = self.dealer_near(at) {
            if let Some(vid) = self.take_stock(dealer, model.class) {
                let used = self.vehicles.cars[vid].model;
                let paid = price.min(used.price() * 0.6);
                let car = &mut self.vehicles.cars[vid];
                car.owner = id;
                car.dealer = None;
                car.since = tick;
                let c = &mut self.citizens[id];
                c.car = Some(vid);
                c.owns_car = true;
                c.vehicle = Some(used);
                let name = self.buildings[dealer].name.clone();
                if let Some(bz) = self.buildings[dealer].business_mut() {
                    bz.revenue_today += paid * 0.5;
                    bz.deals += 1;
                }
                let purse = self.purse_of(id);
                self.transfer(purse, self.business_account(dealer).unwrap_or(Account::Outside), paid * 0.5, Kind::Cars);
                self.transfer(purse, Account::Outside, paid * 0.5, Kind::Cars);
                self.vehicles.stats.bought_today += 1;
                self.citizens[id].remember(tick, format!("Bought a used {} at {name}.", model_label(&used)));
                return Some(paid);
            }
            if let Some(spot) = self.free_forecourt(dealer) {
                self.new_car(id, model, CarPlace::Parked(spot), CarEvent::Bought);
                // The forecourt is not a parking space anyone counts.
                let name = self.buildings[dealer].name.clone();
                if let Some(bz) = self.buildings[dealer].business_mut() {
                    // The dealer's margin; the rest goes to the maker out of town.
                    bz.revenue_today += price * 0.25;
                    bz.deals += 1;
                }
                let purse = self.purse_of(id);
                self.transfer(purse, self.business_account(dealer).unwrap_or(Account::Outside), price * 0.25, Kind::Cars);
                self.transfer(purse, Account::Outside, price * 0.75, Kind::Cars);
                self.vehicles.stats.bought_today += 1;
                self.citizens[id].remember(tick, format!("Bought {} at {name}.", crate::names::a(&model_label(&model))));
                return Some(price);
            }
        }
        let lot = self.building_lot(home)?;
        lot.car_segment?;
        // [r26-movebugs] (PT31-24) Ordered: it is driven in during the day,
        // when the maker's drivers work (`dispatch_car_orders`), not
        // straight away. The cars chosen at midnight (hundreds a night on
        // Harvey's DC2) all set off at once and came in as a convoy: 15
        // "being delivered" cars queued at one off-ramp at 04:24.
        let spot = ParkSpot { kind: ParkKind::Dealer, building: None, pos: at, since: tick, ..Default::default() };
        let vid = self.new_car(id, model, CarPlace::Parked(spot), CarEvent::BoughtOutOfTown);
        self.vehicles.stats.bought_today += 1;
        self.citizens[id].remember(tick, format!("Ordered {} from out of town. It'll be driven in during the day.", crate::names::a(&model_label(&model))));
        let purse = self.purse_of(id);
        let paid = self.transfer(purse, Account::Outside, price, Kind::Cars);
        // What was really paid, back if the order is cancelled.
        self.vehicles.order_price.insert(vid, paid);
        Some(price)
    }

    /// Drive a car waiting on a dealer's forecourt to its owner's home.
    pub(in crate::world) fn deliver_car(&mut self, vid: VehicleId) {
        let Some(owner) = self.vehicles.cars.get(vid).map(|c| c.owner) else { return };
        let Some(home) = self.citizens.get(owner).and_then(|c| c.home) else { return };
        let Some(lot) = self.building_lot(home) else { return };
        let Some((seg, pt)) = lot.car_segment.map(|s| (s, lot.car_point)) else { return };
        self.drive_from_spot(vid, seg, pt, CitizenId::default(), Errand::Deliver);
    }

    /// Sell the citizen's car: it becomes the dealer's (out of town without
    /// a dealer in reach) and stays where it is parked until the dealer's
    /// driver fetches it during working hours (`hourly_dealers`), so a
    /// morning's sales do not all set off in one line at the same minute.
    /// A car on the road is not sold. Returns the money got: [ledger] its
    /// worth (at most `cap`), paid into the seller's purse from the trade
    /// out of town.
    pub(in crate::world) fn sell_car(&mut self, id: CitizenId, reason: &str, cap: f32) -> Option<f32> {
        let vid = self.citizens.get(id)?.car?;
        let car = self.vehicles.cars.get(vid)?;
        let spot = *car.spot()?;
        // [parking] Not while it is on a tow truck or in the pound.
        // [r26-movebugs] (PT31-24) Nor still on order out of town.
        if matches!(spot.kind, ParkKind::Hooked | ParkKind::Pound) || spot.booted || (spot.kind == ParkKind::Dealer && spot.building.is_none()) {
            return None;
        }
        let worth = used_car_worth(car.model).min(cap);
        let tick = self.clock.tick;
        let dealer = self.dealer_near(spot.pos);
        if let Some(bz) = dealer.and_then(|d| self.buildings.get_mut(d)).and_then(|b| b.business_mut()) {
            bz.deals += 1;
        }
        // The owner is done with it: it is the dealer's now. (A space it
        // holds at home is let go of only when it is fetched.)
        let car = &mut self.vehicles.cars[vid];
        car.owner = CitizenId::default();
        car.dealer = Some(dealer.unwrap_or_default());
        car.since = tick;
        car.spare = false;
        car.usual = false;
        let c = &mut self.citizens[id];
        c.car = None;
        c.owns_car = false;
        c.vehicle = None;
        c.parked_at = None;
        c.remember(tick, reason.to_string());
        self.vehicles.stats.sold_today += 1;
        let purse = self.purse_of(id);
        self.transfer(Account::Outside, purse, worth, Kind::Cars);
        Some(worth)
    }

    /// [r19-fix3] Sell the citizen's car out of the pound (Harvey: a towed
    /// car could never be sold, `sell_car` refuses it, and its owner was
    /// stuck with it). A dealer near the pound buys it as it stands: the
    /// price ([`used_car_worth`]) pays the pound's fee and storage first,
    /// the owner gets the rest; the dealer's driver fetches it from the
    /// yard in working hours (`hourly_dealers`). A pound out of town sells
    /// it on to the trade there (the car leaves the record). Returns what
    /// the owner got, `None` when their car is not in a pound.
    pub(in crate::world) fn sell_from_pound(&mut self, id: CitizenId) -> Option<f32> {
        let vid = self.citizens.get(id)?.car?;
        let car = self.vehicles.cars.get(vid).filter(|c| c.owner == id)?;
        let spot = *car.spot().filter(|s| s.kind == ParkKind::Pound && !s.booted)?;
        let price = used_car_worth(car.model);
        let model = car.model;
        let fee = self.release_fee(&spot).min(price);
        let net = price - fee;
        let tick = self.clock.tick;
        let dealer = if spot.building.is_some() { self.dealer_near(spot.pos) } else { None };
        let pound_name = spot.building.and_then(|b| self.buildings.get(b)).map_or_else(|| "the pound out of town".to_string(), |b| b.name.clone());
        let dealer_name = dealer.and_then(|d| self.buildings.get(d)).map_or_else(|| "the trade out of town".to_string(), |b| b.name.clone());
        // [ledger] The dealer's money (from out of town, as `sell_car`'s):
        // the fee to the pound, the rest to the owner.
        let pound_acc = spot.building.and_then(|b| self.business_account(b)).unwrap_or(Account::Outside);
        self.transfer(Account::Outside, pound_acc, fee, Kind::Fees);
        if let Some(bz) = spot.building.and_then(|b| self.buildings.get_mut(b)).and_then(|b| b.business_mut()) {
            bz.revenue_today += fee;
            bz.deals += 1;
        }
        if let Some(bz) = dealer.and_then(|d| self.buildings.get_mut(d)).and_then(|b| b.business_mut()) {
            bz.deals += 1;
        }
        let purse = self.purse_of(id);
        self.transfer(Account::Outside, purse, net, Kind::Cars);
        let c = &mut self.citizens[id];
        c.car = None;
        c.owns_car = false;
        c.vehicle = None;
        c.parked_at = None;
        c.remember(tick, format!("Sold the {} in the pound at {pound_name} to {dealer_name}. They paid the {fee:.0} fee out of the price; {net:.0} left for me.", model_label(&model)));
        c.thought = "Sold the car out of the pound. Good riddance.".to_string();
        self.vehicles.stats.sold_today += 1;
        let s = &mut self.enforcement.stats;
        s.pound_sales_today += 1;
        s.pound_sales_total += 1;
        s.pound_sale_money_today += net;
        let car = &mut self.vehicles.cars[vid];
        car.owner = CitizenId::default();
        car.dealer = Some(dealer.unwrap_or_default());
        car.since = tick;
        car.spare = false;
        car.usual = false;
        // Out of town the trade takes it there; from a yard in town with no
        // dealer in reach the trade's drivers fetch it (`hourly_dealers`).
        if spot.building.is_none() {
            self.drop_car(vid, CarEvent::Sold);
        }
        Some(net)
    }

    /// [carlife] Cars the used-car line along dealer `d`'s frontage holds
    /// (its front row; the new cars the dealership is drawn with stand
    /// behind it).
    pub(in crate::world) fn forecourt_room(&self, d: BuildingId) -> u16 {
        self.building_lot(d).map_or(1, |lot| ((lot.front_edge[0].distance(lot.front_edge[1]) - 4.0) / FORECOURT_PITCH).floor().max(1.0) as u16).min(FORECOURT_CARS)
    }

    /// [carlife] Where the `n`th car stands on dealer `d`'s forecourt: the
    /// used-car line inside its lot along the frontage, facing the street
    /// (further rows only for cars squeezed in beyond it).
    pub(in crate::world) fn forecourt_spot(&self, d: BuildingId, n: u16) -> Option<ParkSpot> {
        let mut spot = self.building_spot(ParkKind::Dealer, d)?;
        let lot = self.building_lot(d)?;
        let inward = (-lot.front_dir).normalize_or_zero();
        let along = Vec2::new(-inward.y, inward.x);
        let front = (lot.front_edge[0] + lot.front_edge[1]) * 0.5;
        let per_row = self.forecourt_room(d).max(1);
        let (row, col) = (n / per_row, n % per_row);
        let lateral = (col as f32 - (per_row - 1) as f32 * 0.5) * FORECOURT_PITCH;
        let p = front + inward * (3.6 + row as f32 * 6.5) + along * lateral;
        spot.pos = if crate::geom::point_in_polygon(p, &lot.polygon) { p } else { lot.center };
        spot.heading = lot.front_dir.y.atan2(lot.front_dir.x);
        spot.slot = n;
        Some(spot)
    }

    /// [carlife] Cars on dealer `d`'s forecourt (its used stock).
    pub(in crate::world) fn forecourt_cars(&self, d: BuildingId) -> Vec<VehicleId> {
        self.vehicles.cars.iter().filter(|(_, c)| c.dealer == Some(d) && c.spot().is_some_and(|s| s.kind == ParkKind::Dealer && s.building == Some(d))).map(|(id, _)| id).collect()
    }

    /// [carlife] A free place on the forecourt of `d`, if there is room.
    fn free_forecourt(&self, d: BuildingId) -> Option<ParkSpot> {
        let taken: std::collections::HashSet<u16> = self.vehicles.cars.values().filter_map(|c| c.spot().filter(|s| s.kind == ParkKind::Dealer && s.building == Some(d)).map(|s| s.slot)).collect();
        let n = (0..self.forecourt_room(d)).find(|n| !taken.contains(n))?;
        self.forecourt_spot(d, n)
    }

    /// [carlife] Put a car that is the dealer's onto forecourt spot `spot`.
    fn onto_forecourt(&mut self, vid: VehicleId, d: BuildingId, spot: ParkSpot) {
        let car = &mut self.vehicles.cars[vid];
        car.owner = CitizenId::default();
        car.dealer = Some(d);
        car.place = CarPlace::Driving(CarId::default());
        self.park_at(vid, spot);
    }

    /// [carlife] A car being sold reached the end of its route: onto the
    /// dealer's forecourt as used stock; at the map edge (sold to the trade
    /// out of town) it leaves the city; with the forecourt full it drives
    /// on out of town. It never vanishes in front of the dealer.
    pub(in crate::world) fn sale_arrived(&mut self, car_id: CarId, d: BuildingId, vid: Option<VehicleId>) {
        let at_edge = self.at_map_edge(car_id);
        let pos = self.traffic.cars.get(car_id).map(|c| c.pos).unwrap_or_default();
        let Some(vid) = vid.filter(|v| self.vehicles.cars.contains_key(*v)) else {
            if !at_edge && self.redirect_out(car_id) {
                self.traffic.cars[car_id].errand = Errand::Sale(BuildingId::default());
                return;
            }
            self.traffic.remove_car(car_id);
            return;
        };
        let dealer_here = self.buildings.contains_key(d);
        if dealer_here {
            if let Some(spot) = self.free_forecourt(d) {
                self.traffic.remove_car(car_id);
                self.onto_forecourt(vid, d, spot);
                return;
            }
        }
        if at_edge {
            self.traffic.remove_car(car_id);
            self.drop_car(vid, CarEvent::Sold);
            return;
        }
        if self.redirect_out(car_id) {
            self.traffic.cars[car_id].errand = Errand::Sale(BuildingId::default());
            return;
        }
        // No way out from here: it parks (on the forecourt, squeezed in,
        // or by the road) and the trade fetches it another day.
        self.traffic.remove_car(car_id);
        let n = if dealer_here { self.forecourt_cars(d).len() as u16 } else { 0 };
        match dealer_here.then(|| self.forecourt_spot(d, n)).flatten() {
            Some(spot) => self.onto_forecourt(vid, d, spot),
            None => {
                let car = &mut self.vehicles.cars[vid];
                car.owner = CitizenId::default();
                car.dealer = Some(BuildingId::default());
                car.place = CarPlace::Driving(CarId::default());
                self.park_stranded(vid, pos);
            }
        }
    }

    /// [carlife] Hourly in working hours: dealers' drivers fetch the cars
    /// they bought (a few an hour each, each car from an hour of its own),
    /// and stock that has stood on a forecourt for `STOCK_DAYS` goes out of
    /// town to the trade. A car whose dealer has closed is fetched by the
    /// trade instead.
    pub(in crate::world) fn hourly_dealers(&mut self) {
        self.recall_stuck_deliveries();
        // [r26-movebugs] (PT31-24) Cars ordered from out of town (in their
        // own hours, `ORDER_HOURS`).
        self.dispatch_car_orders();
        let hour = self.clock.hour();
        if !(DEALER_HOURS.0..DEALER_HOURS.1).contains(&hour) {
            return;
        }
        let tick = self.clock.tick;
        let day = self.clock.day();
        let span = DEALER_HOURS.1 - DEALER_HOURS.0;
        // Cars sold waiting on forecourts go out to their new owners, a
        // few an hour from each dealer.
        let waiting: Vec<(VehicleId, Option<BuildingId>)> = self.vehicles.cars.iter().filter(|(_, c)| c.dealer.is_none()).filter_map(|(id, c)| c.spot().filter(|s| s.kind == ParkKind::Dealer && s.building.is_some()).map(|s| (id, s.building))).collect();
        let mut sent: std::collections::HashMap<Option<BuildingId>, u32> = std::collections::HashMap::new();
        for (vid, d) in waiting {
            let n = sent.entry(d).or_insert(0);
            if *n >= DELIVER_PER_HOUR {
                continue;
            }
            *n += 1;
            self.deliver_car(vid);
        }
        let mut fetched: std::collections::HashMap<BuildingId, u32> = std::collections::HashMap::new();
        // [r39-cars] The ones sold first go first (in the order of their
        // ids the last of them waited for good).
        let mut jobs: Vec<(u64, VehicleId, BuildingId, ParkSpot)> = self.vehicles.cars.iter().filter_map(|(id, c)| Some((c.since, id, c.dealer?, *c.spot()?))).collect();
        jobs.sort_by_key(|&(since, id, ..)| (since, id));
        let late = |since: u64| tick.saturating_sub(since) > 1440;
        let mut traded = 0usize;
        let trade_cap = jobs.iter().filter(|(since, _, _, s)| late(*since) && s.kind != ParkKind::Dealer).count().div_ceil(TRADE_SHARE).max(TRADE_PER_HOUR_MIN);
        for (since, vid, d, spot) in jobs {
            // [r19-fix3] A car bought out of a pound in town is fetched from
            // the yard (the fee is paid); one on a tow truck is not.
            if spot.kind == ParkKind::Hooked || (spot.kind == ParkKind::Pound && spot.building.is_none()) || spot.booted {
                continue;
            }
            let h = crate::hash::mix2(slotmap::Key::data(&vid).as_ffi(), day);
            let open = self.buildings.get(d).is_some_and(|b| b.operating());
            if spot.kind == ParkKind::Dealer && spot.building == Some(d) && open {
                // Stock: to the trade once it has stood long enough.
                if tick.saturating_sub(spot.since) < STOCK_DAYS * 1440 || hour != DEALER_HOURS.0 + h % span {
                    continue;
                }
                if self.drive_out_of_town(vid, Errand::Sale(BuildingId::default())).is_none() {
                    self.drop_car(vid, CarEvent::Sold);
                }
                continue;
            }
            // Waiting to be fetched: each car from an hour of its own on.
            if hour < DEALER_HOURS.0 + h % (span - 1) {
                continue;
            }
            // Sold a day ago and still not fetched (more sold than the
            // dealer's drivers fetch, or it could not get through): the
            // trade out of town takes it, so many an hour across the city,
            // each off the map by its nearest road out.
            if late(since) {
                if traded < trade_cap {
                    traded += 1;
                    if self.drive_out_of_town(vid, Errand::Sale(BuildingId::default())).is_none() {
                        self.drop_car(vid, CarEvent::Scrapped);
                    }
                }
                continue;
            }
            let n = fetched.entry(d).or_insert(0);
            if *n >= FETCH_PER_HOUR {
                continue;
            }
            *n += 1;
            let stop = if open { self.truck_stop(d) } else { None };
            let driven = match stop {
                Some((seg, pt)) => self.drive_from_spot(vid, seg, pt, CitizenId::default(), Errand::Sale(d)),
                None => None,
            };
            let driven = driven.or_else(|| self.drive_out_of_town(vid, Errand::Sale(BuildingId::default())));
            if driven.is_none() {
                // Nobody can drive it away: it goes for scrap where it stands.
                self.drop_car(vid, CarEvent::Scrapped);
            }
        }
    }

    /// [r26-movebugs] (PT31-24) Is this car ordered from out of town and
    /// not yet driven in (`buy_car`)?
    pub(in crate::world) fn car_on_order(&self, vid: VehicleId) -> bool {
        self.vehicles.cars.get(vid).is_some_and(|c| c.dealer.is_none() && c.spot().is_some_and(|s| s.kind == ParkKind::Dealer && s.building.is_none()))
    }

    /// [r26-movebugs] (PT31-24) Hourly in the delivery hours: cars ordered
    /// from out of town are driven in, each from an hour of its own (by a
    /// hash of the car), no more than `ORDERS_PER_AREA` an hour to one
    /// part of town (an `ORDER_AREA` square round the home) and no more
    /// across the city than leaves the rest for the hours left, each by a
    /// road in picked for it (`route_from_edge`). An order not out by the
    /// end of the day goes first the next.
    fn dispatch_car_orders(&mut self) {
        let hour = self.clock.hour();
        if !(ORDER_HOURS.0..ORDER_HOURS.1).contains(&hour) {
            return;
        }
        let tick = self.clock.tick;
        let mut orders: Vec<(u64, VehicleId, Vec2)> = self
            .vehicles
            .cars
            .iter()
            .filter(|(id, _)| self.car_on_order(*id))
            .filter_map(|(id, c)| c.spot().map(|s| (s.since, id, s.pos)))
            .collect();
        if orders.is_empty() {
            return;
        }
        orders.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let span = ORDER_HOURS.1 - ORDER_HOURS.0;
        let left = (ORDER_HOURS.1 - hour).max(1) as usize;
        let cap = orders.len().div_ceil(left).max(ORDERS_PER_HOUR_MIN);
        let area = |p: Vec2| ((p.x / ORDER_AREA).floor() as i32, (p.y / ORDER_AREA).floor() as i32);
        // Sent this hour, by the part of town they go to.
        let mut busy: std::collections::HashMap<(i32, i32), u32> = std::collections::HashMap::new();
        let mut sent = 0usize;
        for (since, vid, at) in orders {
            if sent >= cap {
                break;
            }
            // Its own hour, unless it has waited a day already.
            let own = ORDER_HOURS.0 + crate::hash::mix2(slotmap::Key::data(&vid).as_ffi(), 0x0d3e) % span;
            if hour < own && tick.saturating_sub(since) < 1440 {
                continue;
            }
            // (One that has waited a day goes whatever else goes there.)
            let n = busy.entry(area(at)).or_insert(0);
            if *n >= ORDERS_PER_AREA && tick.saturating_sub(since) < 1440 {
                continue;
            }
            if self.drive_order_in(vid) {
                *n += 1;
                sent += 1;
            }
        }
    }

    /// [r26-movebugs] (PT31-24) Drive a car on order in from the edge of
    /// the map to its owner's home. With no road in to the home, the
    /// maker's transporter leaves it near the home (`park_stranded`); with
    /// no home any more the order is cancelled. False when it is not on
    /// the road.
    pub(in crate::world) fn drive_order_in(&mut self, vid: VehicleId) -> bool {
        let owner = self.vehicles.cars[vid].owner;
        let Some(home) = self.citizens.get(owner).and_then(|c| c.home) else {
            self.cancel_order(vid);
            return false;
        };
        let route = self.building_lot(home).and_then(|l| l.car_segment.map(|s| (s, l.car_point))).and_then(|(seg, pt)| crate::prof!("bc_route_from_edge", self.route_from_edge(seg, pt)));
        let Some((route, s0, s1)) = route else {
            if let Some(at) = self.building_entrance(home) {
                self.vehicles.cars[vid].place = CarPlace::Driving(CarId::default());
                self.park_stranded(vid, at);
            }
            return false;
        };
        self.unpark(vid);
        self.vehicles.order_price.remove(&vid);
        let color = self.vehicles.cars[vid].color;
        let model = self.vehicles.cars[vid].model;
        let car = self.traffic.spawn_car(CitizenId::default(), None, route, s0, s1, color);
        self.vehicles.cars[vid].place = CarPlace::Driving(car);
        let c = &mut self.traffic.cars[car];
        c.model = model;
        c.owned = Some(vid);
        c.errand = Errand::Deliver;
        true
    }

    /// [r26-movebugs] (PT31-24) Cancel an order not yet driven in: the
    /// money back to the owner (if still in town), the car never made.
    pub(in crate::world) fn cancel_order(&mut self, vid: VehicleId) {
        let paid = self.vehicles.order_price.remove(&vid).unwrap_or(0.0);
        let owner = self.vehicles.cars.get(vid).map(|c| c.owner);
        if let Some(owner) = owner.filter(|o| self.citizens.contains_key(*o)) {
            if paid > 0.0 {
                let purse = self.purse_of(owner);
                self.transfer(Account::Outside, purse, paid, Kind::Cars);
            }
            self.citizens[owner].remember(self.clock.tick, "The car ordered from out of town was cancelled; the money came back.".to_string());
        }
        self.drop_car(vid, CarEvent::OrderCancelled);
    }

    /// [r26-movebugs] (PT31-17) Is this car a delivery to its new owner,
    /// now looking for a space at their home? Its errand says `Deliver`
    /// until it first fails to find one there; after that only the car
    /// says so: an owned car with nobody of the city's at the wheel.
    pub(in crate::world) fn delivery_hunting(&self, id: CarId) -> bool {
        self.traffic.cars.get(id).is_some_and(|c| {
            matches!(c.errand, Errand::Search { .. } | Errand::ToKerb | Errand::ToLot(_)) && !self.citizens.contains_key(c.citizen) && c.owned.and_then(|v| self.vehicles.cars.get(v)).is_some_and(|o| self.citizens.contains_key(o.owner))
        })
    }

    /// [r26-movebugs] (PT31-17) The home a delivery is being driven to:
    /// its new owner's (also once it is looking for a space there).
    pub(in crate::world) fn delivery_home(&self, id: CarId) -> Option<BuildingId> {
        let c = self.traffic.cars.get(id)?;
        if c.errand != Errand::Deliver && !self.delivery_hunting(id) {
            return None;
        }
        let owner = self.vehicles.cars.get(c.owned?)?.owner;
        self.citizens.get(owner)?.home
    }

    /// [r26-movebugs] (PT31-17) Minutes this car has been looking for a
    /// space: by its own clock, else (a car on the road from an older save)
    /// by its driver's.
    pub(in crate::world) fn hunted_for(&self, c: &crate::traffic::Car, tick: u64) -> u64 {
        if c.drive.hunt_since > 0 {
            return tick.saturating_sub(c.drive.hunt_since);
        }
        self.citizens.get(c.citizen).filter(|z| z.commute.search_since > 0).map_or(0, |z| tick.saturating_sub(z.commute.search_since))
    }

    /// [carlife] Dealer traffic stuck in a jam it made (a player's save:
    /// hundreds of deliveries queued to pull out at one dealer's door and
    /// over a thousand sold cars crawling for days towards it, from before
    /// trades were spread over the day): a delivery stood at the kerb for
    /// half an hour goes back onto the forecourt to be delivered in turn; a
    /// sold car stood still that long (or four times as long on the way as it
    /// should be) pulls in where it is, to be fetched
    /// by the trade later. Neither leaves the city.
    fn recall_stuck_deliveries(&mut self) {
        self.finish_overdue_deliveries();
        let tick = self.clock.tick;
        let stuck: Vec<(CarId, VehicleId, Vec2, bool)> = self
            .traffic
            .cars
            .iter()
            .filter(|(_, c)| c.hold <= 0.0 && !c.in_stunt() && !c.crashed())
            .filter(|(_, c)| {
                let overdue = c.drive.expected_min > 0.0 && tick.saturating_sub(c.drive.trip_start) as f32 > (c.drive.expected_min * 4.0).max(120.0);
                (c.errand == Errand::Deliver && c.entering && c.stalled > 1800.0) || (matches!(c.errand, Errand::Sale(_)) && (c.stalled > 1800.0 || overdue))
            })
            .filter_map(|(id, c)| Some((id, c.owned?, c.pos, c.errand == Errand::Deliver)))
            .collect();
        for (cid, vid, pos, delivery) in stuck {
            if !self.vehicles.cars.contains_key(vid) {
                continue;
            }
            if delivery {
                let Some(d) = self.dealer_near(pos) else { continue };
                let n = self.vehicles.cars.values().filter(|c| c.spot().is_some_and(|s| s.kind == ParkKind::Dealer && s.building == Some(d))).count() as u16;
                let Some(spot) = self.free_forecourt(d).or_else(|| self.forecourt_spot(d, n)) else { continue };
                self.traffic.remove_car(cid);
                self.vehicles.cars[vid].place = CarPlace::Driving(CarId::default());
                self.park_at(vid, spot);
            } else {
                let errand = self.traffic.cars[cid].errand;
                self.traffic.remove_car(cid);
                let car = &mut self.vehicles.cars[vid];
                car.owner = CitizenId::default();
                if car.dealer.is_none() {
                    car.dealer = Some(match errand {
                        Errand::Sale(d) => d,
                        _ => BuildingId::default(),
                    });
                }
                car.place = CarPlace::Driving(CarId::default());
                self.park_stranded(vid, pos);
            }
        }
    }

    /// [r26-movebugs] (PT31-17) A delivery overdue (four times as long on
    /// the way as it should be, at least two hours, or an hour looking for
    /// a space at the home) is left at the nearest space to the owner's
    /// home (a legal kerb or a lot near it, else squeezed in on their
    /// street, `park_stranded`), and the owner is told where. Sold cars
    /// had this rule; deliveries had only the one for a car stuck pulling
    /// out, so a pickup with no space at its owner's home circled Harvey's
    /// city for 3.7 days.
    pub(in crate::world) fn finish_overdue_deliveries(&mut self) {
        let tick = self.clock.tick;
        let overdue: Vec<(CarId, VehicleId, BuildingId)> = self
            .traffic
            .cars
            .iter()
            .filter(|(_, c)| c.hold <= 0.0 && !c.in_stunt() && !c.crashed() && !c.entering)
            .filter(|(_, c)| {
                let late = c.drive.trip_start > 0 && tick.saturating_sub(c.drive.trip_start) as f32 > (c.drive.expected_min * 4.0).max(120.0);
                late || self.hunted_for(c, tick) > super::HUNT_GIVE_UP
            })
            .filter_map(|(id, c)| Some((id, c.owned?, self.delivery_home(id)?)))
            .collect();
        for (cid, vid, home) in overdue {
            if !self.vehicles.cars.contains_key(vid) {
                continue;
            }
            let Some(at) = self.building_entrance(home) else { continue };
            self.traffic.remove_car(cid);
            self.vehicles.cars[vid].place = CarPlace::Driving(CarId::default());
            self.park_stranded(vid, at);
            self.vehicles.stats.deliveries_left_near_home_total += 1;
            let owner = self.vehicles.cars[vid].owner;
            let street = self.vehicles.cars[vid].spot().map_or_else(|| "the street".to_string(), |s| self.street_name_near(s.pos));
            if let Some(o) = self.citizens.get_mut(owner) {
                o.remember(tick, format!("The new car came at last. They left it on {street}, near home."));
            }
        }
    }

    /// [carlife] A used car off dealer `d`'s forecourt for a buyer wanting
    /// `class`: the same class if there is one, else any.
    fn take_stock(&self, d: BuildingId, class: VehicleClass) -> Option<VehicleId> {
        let stock = self.forecourt_cars(d);
        stock.iter().copied().find(|v| self.vehicles.cars[*v].model.class == class).or_else(|| stock.first().copied())
    }

    /// The owner is leaving town: the car goes with them, off the map.
    pub(in crate::world) fn car_emigrates(&mut self, id: CitizenId) {
        let Some(vid) = self.citizens.get(id).and_then(|c| c.car) else { return };
        let Some(car) = self.vehicles.cars.get(vid) else { return };
        match car.place {
            // [parking] On a tow truck or in a pound out of town: left
            // behind, it leaves the record with its owner.
            CarPlace::Parked(s) if s.kind == ParkKind::Hooked || (s.kind == ParkKind::Pound && s.building.is_none()) => {
                self.drop_car(vid, CarEvent::Emigrated);
            }
            // [boot] Clamped: left for the tow truck; unclaimed at the
            // pound, it is auctioned and driven away.
            CarPlace::Parked(s) if s.booted => {}
            // [r26-movebugs] (PT31-24) Still on order: cancelled.
            CarPlace::Parked(_) if self.car_on_order(vid) => {
                self.cancel_order(vid);
            }
            CarPlace::Parked(_) => {
                if self.drive_out_of_town(vid, Errand::Leave).is_none() {
                    // No road out: the car leaves the record with its owner.
                    self.drop_car(vid, CarEvent::Emigrated);
                }
            }
            CarPlace::Driving(cid) => {
                let ok = self.traffic.cars.contains_key(cid) && self.redirect_out(cid);
                if ok {
                    let c = &mut self.traffic.cars[cid];
                    c.errand = Errand::Leave;
                    c.citizen = CitizenId::default();
                } else {
                    self.traffic.remove_car(cid);
                    self.drop_car(vid, CarEvent::Emigrated);
                }
            }
        }
        if let Some(c) = self.citizens.get_mut(id) {
            c.car = None;
            c.owns_car = false;
        }
    }

    /// Buy a bike at a shop near home (goods or gadgets), or online from
    /// out of town. Returns the price.
    pub(in crate::world) fn buy_bike(&mut self, id: CitizenId, reason: &str) -> f32 {
        let tick = self.clock.tick;
        let at = self.citizens[id].home.and_then(|h| self.building_entrance(h)).unwrap_or(self.citizens[id].pos);
        let shop = self.bike_shop_near(at);
        let name = match shop {
            Some(s) => {
                if let Some(bz) = self.buildings[s].business_mut() {
                    bz.revenue_today += BIKE_PRICE * 0.4;
                    bz.deals += 1;
                }
                let purse = self.purse_of(id);
                self.transfer(purse, self.business_account(s).unwrap_or(Account::Outside), BIKE_PRICE * 0.4, Kind::Cars);
                self.transfer(purse, Account::Outside, BIKE_PRICE * 0.6, Kind::Cars);
                self.buildings[s].name.clone()
            }
            None => {
                let purse = self.purse_of(id);
                self.transfer(purse, Account::Outside, BIKE_PRICE, Kind::Cars);
                "a shop out of town".to_string()
            }
        };
        let c = &mut self.citizens[id];
        c.owns_bike = true;
        c.remember(tick, format!("{reason} Bought a bike at {name}."));
        self.vehicles.stats.bikes_bought_today += 1;
        BIKE_PRICE
    }
}
