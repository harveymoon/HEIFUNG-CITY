//! Units (patrol cars, engines, ambulances) and the people in custody or
//! in hospital.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitKind {
    FireEngine,
    PoliceCar,
    Ambulance,
}

impl UnitKind {
    /// [r37-people] (audit #69) In slot order (the per-service response
    /// figures: fire, police, ambulance).
    pub const ALL: [UnitKind; 3] = [UnitKind::FireEngine, UnitKind::PoliceCar, UnitKind::Ambulance];

    /// Its slot in the per-service figures (`IncidentKind::slot`).
    pub fn slot(self) -> usize {
        self as usize
    }

    /// [r37-people] (audit #69) The service that runs it: the one bridge
    /// between the slot order and the coverage order
    /// (`ServiceKind::COVERING`, police first).
    pub fn service(self) -> ServiceKind {
        match self {
            UnitKind::FireEngine => ServiceKind::Fire,
            UnitKind::PoliceCar => ServiceKind::Police,
            UnitKind::Ambulance => ServiceKind::Health,
        }
    }

    /// [r39-cars] Bumper to bumper, as it is drawn: a ladder truck 10 m, a
    /// patrol car 4.8 m, a box ambulance 6.7 m. A line of them kept a car's
    /// 4.5 m and was drawn one inside the next.
    pub fn length(self) -> f32 {
        match self {
            UnitKind::FireEngine => 10.0,
            UnitKind::PoliceCar => 4.8,
            UnitKind::Ambulance => 6.7,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UnitKind::FireEngine => "fire engine",
            UnitKind::PoliceCar => "police car",
            UnitKind::Ambulance => "ambulance",
        }
    }

    pub fn call_sign(self) -> &'static str {
        match self {
            UnitKind::FireEngine => "Engine",
            UnitKind::PoliceCar => "Car",
            UnitKind::Ambulance => "Medic",
        }
    }

    /// Workers it takes to put one on the road.
    pub fn crew(self) -> usize {
        match self {
            UnitKind::FireEngine => 3,
            UnitKind::PoliceCar | UnitKind::Ambulance => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitState {
    /// In the station.
    Idle,
    Responding,
    OnScene,
    Transporting,
    Returning,
    /// Police on patrol, ambulances on standby: crewed and free, out in the
    /// district (driving to the next beat, or parked on it).
    Patrol,
    /// [emergency] Chasing a suspect's car (`Services::chases`).
    Pursuing,
}

impl UnitState {
    pub fn label(self) -> &'static str {
        match self {
            UnitState::Idle => "in station",
            UnitState::Patrol => "on patrol",
            UnitState::Responding => "responding",
            UnitState::OnScene => "on scene",
            UnitState::Transporting => "transporting",
            UnitState::Returning => "returning",
            UnitState::Pursuing => "in pursuit",
        }
    }
}

/// One vehicle and its crew.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Unit {
    pub kind: UnitKind,
    pub station: BuildingId,
    /// Number at its station, from 1.
    pub number: u8,
    pub state: UnitState,
    /// The car on the road while driving.
    pub car: Option<CarId>,
    pub incident: Option<u32>,
    /// Where it stands when not driving (on scene, at the hospital door).
    pub pos: Vec2,
    pub heading: f32,
    /// Hospital it is driving a patient to.
    pub hospital: Option<BuildingId>,
    /// On patrol, parked on a beat: when it moves on.
    #[serde(default)]
    pub patrol_until: u64,
    /// [services] Its station is gone: it is driving off the map, where it
    /// leaves the world (it takes no calls any more).
    #[serde(default)]
    pub leaving: bool,
    /// [fire-scene] A fire engine packing up on scene after its fire ended
    /// (`incident` still names it): it leaves at this tick. 0 otherwise.
    #[serde(default)]
    pub packing_until: u64,
}

impl Unit {
    /// On a job: responding, on scene, transporting. Units in the station,
    /// on patrol or driving home are free for the next call.
    pub fn busy(&self) -> bool {
        matches!(self.state, UnitState::Responding | UnitState::OnScene | UnitState::Transporting | UnitState::Pursuing)
    }

    /// Out of the station (so a crew is aboard).
    pub fn out(&self) -> bool {
        self.state != UnitState::Idle
    }

    /// Lights and sirens: on the way to a job or carrying a patient.
    pub fn lights(&self) -> bool {
        matches!(self.state, UnitState::Responding | UnitState::Transporting | UnitState::OnScene | UnitState::Pursuing)
    }

    /// [r45-apart] Driving to where it will stand at the curb: a call, a stop on its
    /// beat. (An engine at a fire has a place of its own: `World::park_engine`.)
    pub fn pulls_in(&self) -> bool {
        self.state == UnitState::Patrol || self.state == UnitState::Responding && self.kind != UnitKind::FireEngine
    }

    /// [fire-scene] Packing up on scene after the fire ended.
    pub fn packing(&self) -> bool {
        self.state == UnitState::OnScene && self.packing_until > 0
    }
}

/// Someone in custody until `until`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Custody {
    pub citizen: CitizenId,
    /// The jail, or the police station holding them.
    pub at: BuildingId,
    pub jailed: bool,
    pub until: u64,
}

/// A patient in a hospital bed.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Admission {
    pub citizen: CitizenId,
    pub hospital: BuildingId,
    pub until: u64,
}
