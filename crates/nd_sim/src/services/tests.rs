use super::*;
use crate::ports::PortKind;
use crate::power::PowerPlantKind;
use crate::rail::RailFacility;

#[test]
fn buildings_tool_categories_hold_every_placeable_once() {
    let mut seen: Vec<Placeable> = Vec::new();
    for cat in BuildCategory::ALL {
        let items = cat.items();
        assert!(!items.is_empty(), "{cat:?} offers nothing");
        for p in items {
            assert_eq!(p.category(), cat, "{p:?} listed under {cat:?}");
            assert!(!seen.contains(&p), "{p:?} listed twice");
            // [tolls] A toll booth is no building: its collectors are in the upkeep.
            let staffed = p.jobs() > 0 || matches!(p, Placeable::Toll(_));
            // [r34-offroad] The military base is the forces' to run: it pays
            // the city a fee instead of costing upkeep.
            let upkeep = p.upkeep() > 0.0 || p == Placeable::MilitaryBase;
            assert!(p.cost() > 0.0 && upkeep && staffed, "{p:?} has no cost, upkeep or jobs");
            seen.push(p);
        }
    }
    // Power is a sub-category with every plant and every battery size; every service kind is somewhere.
    assert_eq!(BuildCategory::Power.items().len(), PowerPlantKind::ALL.len() + crate::power::BatteryKind::ALL.len());
    for k in ServiceKind::ALL {
        assert!(seen.iter().any(|p| matches!(p, Placeable::Service(s, _) if *s == k)), "{k:?} is not on the menu");
    }
    assert!(seen.contains(&Placeable::BusDepot));
    assert!(crate::tolls::TollSize::OFFERED.iter().all(|&t| BuildCategory::Transit.items().contains(&Placeable::Toll(t))), "toll booths under Transit");
    assert!(seen.contains(&Placeable::Rail(RailFacility::Station)) && seen.contains(&Placeable::Rail(RailFacility::FreightYard)));
    assert!(seen.contains(&Placeable::Dock(PortKind::ShippingPort)) && seen.contains(&Placeable::Dock(PortKind::FerryTerminal)), "docks live under Water");
    // [attractions] the monument, the stadium and the ten landmarks,
    // [r34-wild] and the campground
    assert_eq!(BuildCategory::Attractions.items().len(), 3 + ServiceKind::LANDMARKS.len());
}

#[test]
fn tiers_scale_cost_capacity_and_reach() {
    for k in ServiceKind::ALL {
        let [l, m, h] = Tier::ALL.map(|t| Placeable::Service(k, t));
        assert!(l.cost() < m.cost() && m.cost() < h.cost(), "{k:?} cost");
        assert!(l.upkeep() < m.upkeep() && m.upkeep() < h.upkeep(), "{k:?} upkeep");
        assert!(l.jobs() <= m.jobs() && m.jobs() < h.jobs(), "{k:?} jobs");
        assert!(k.min_area(Tier::Low) < k.min_area(Tier::High));
        if k.coverage_index().is_some() {
            assert!(l.radius() < m.radius() && m.radius() < h.radius(), "{k:?} radius");
            assert!(l.radius() > COVERAGE_FADE, "{k:?} low tier must cover something fully");
        } else if k != ServiceKind::TrashDepot && k != ServiceKind::ParkingEnforcement {
            assert_eq!(m.radius(), 0.0);
        }
        if k.unit_kind().is_some() {
            assert!(k.units(Tier::Low) < k.units(Tier::High));
            // A fully staffed station can crew every vehicle it has.
            for t in Tier::ALL {
                assert!(k.jobs(t) as usize >= k.units(t) * k.unit_kind().unwrap().crew(), "{k:?} {t:?} cannot crew its units");
            }
        }
    }
}

#[test]
fn remote_kinds_parse_with_tiers() {
    assert_eq!(Placeable::parse("police", None), Some(Placeable::Service(ServiceKind::Police, Tier::Mid)));
    assert_eq!(Placeable::parse("fire:high", None), Some(Placeable::Service(ServiceKind::Fire, Tier::High)));
    assert_eq!(Placeable::parse("hospital", Some(Tier::Low)), Some(Placeable::Service(ServiceKind::Health, Tier::Low)));
    assert_eq!(Placeable::parse("clinic", None), Some(Placeable::Service(ServiceKind::Health, Tier::Low)));
    assert_eq!(Placeable::parse("Stadium/LOW", None), Some(Placeable::Service(ServiceKind::Stadium, Tier::Low)));
    assert_eq!(Placeable::parse("solar", Some(Tier::High)), Some(Placeable::Plant(PowerPlantKind::Solar)));
    assert_eq!(Placeable::parse("yard", None), Some(Placeable::Rail(RailFacility::FreightYard)));
    assert_eq!(Placeable::parse("geothermal", None), Some(Placeable::Plant(PowerPlantKind::Geothermal)));
    assert_eq!(Placeable::parse("ferry", None), Some(Placeable::Dock(PortKind::FerryTerminal)));
    assert_eq!(Placeable::parse("vertiport", None), Some(Placeable::Service(ServiceKind::Vertiport, Tier::Mid)));
    assert_eq!(Placeable::parse("skyport:high", None), Some(Placeable::Service(ServiceKind::Vertiport, Tier::High)));
    assert_eq!(Placeable::Service(ServiceKind::Vertiport, Tier::Low).category(), BuildCategory::Transit);
    assert_eq!(Placeable::parse("castle", None), None);
}

/// [r37-people] (audit #5) Every offence is filed as its own crime kind
/// (one each, no two the same); a burglary is not violent, so it does not
/// jump the queue as a robbery did.
#[test]
fn each_offence_is_filed_as_its_own_crime_kind() {
    use crate::crime::Offence;
    let kinds: Vec<CrimeKind> = Offence::ALL.iter().map(|o| o.crime_kind()).collect();
    for (i, k) in kinds.iter().enumerate() {
        assert!(!kinds[..i].contains(k), "{k:?} filed twice");
        assert_eq!(k.label(), Offence::ALL[i].key().replace("murder", "homicide"), "{:?}", Offence::ALL[i]);
    }
    assert!(!Offence::Burglary.crime_kind().violent());
    assert!(Offence::Assault.crime_kind().violent() && Offence::Murder.crime_kind().violent());
}

/// [r37-people] (audit #69) One bridge between the slot order (fire,
/// police, ambulance) and the coverage order (police, fire, health, school).
#[test]
fn unit_slots_and_coverage_order_agree() {
    for (slot, uk) in UnitKind::ALL.iter().enumerate() {
        assert_eq!(uk.slot(), slot);
        assert_eq!(uk.service().unit_kind(), Some(*uk));
    }
    for (k, sk) in ServiceKind::COVERING.iter().enumerate() {
        assert_eq!(sk.coverage_index(), Some(k));
    }
    for ik in [IncidentKind::Fire, IncidentKind::Crime, IncidentKind::Medical, IncidentKind::Crash] {
        assert_eq!(UnitKind::ALL[ik.slot()], ik.unit());
        assert_eq!(ik.service(), ik.unit().service());
    }
}
