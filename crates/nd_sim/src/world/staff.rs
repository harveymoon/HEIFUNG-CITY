//! [r19-staff] Keeping every worker's job title (`crate::roles`) in step
//! with their workplace: on hiring, on the hour (people come and go by many
//! roads: `assign_job`, the mega-blocks, the services, a load), and on load
//! for saves from before roles. The staff list by role for the building
//! pane and the remote API.

use super::*;
use crate::roles::{self, Role, Workplace};

/// One role at a workplace: how many posts, how many filled.
#[derive(Clone, Debug, PartialEq)]
pub struct StaffLine {
    pub role: Role,
    pub posts: u16,
    pub filled: u16,
}

impl World {
    /// The kind of workplace `b` is, for its staff mix.
    pub fn workplace_of(&self, b: BuildingId) -> Option<Workplace> {
        self.buildings.get(b).map(Workplace::of)
    }

    /// Give `b`'s workers their roles: kept where the place has a slot for
    /// them, open slots to the rest (`roles::assign`). Workers whose job is
    /// elsewhere are left alone.
    pub(super) fn staff_roles_of(&mut self, b: BuildingId) {
        let Some(bld) = self.buildings.get(b) else { return };
        if bld.workers.is_empty() {
            return;
        }
        let place = Workplace::of(bld);
        let jobs = bld.jobs as usize;
        let ids: Vec<CitizenId> = bld.workers.iter().copied().filter(|c| self.citizens.get(*c).is_some_and(|x| x.work == Some(b))).collect();
        if ids.is_empty() {
            return;
        }
        let held: Vec<Option<Role>> = ids.iter().map(|c| self.citizens[*c].role).collect();
        let exp: Vec<u32> = ids.iter().map(|c| roles::experience(self.citizens[*c].age, self.citizens[*c].seed)).collect();
        let new = roles::assign(place, jobs, &held, &exp);
        for (c, r) in ids.into_iter().zip(new) {
            self.citizens[c].role = Some(r);
        }
    }

    /// Every workplace's roles, and nobody without a job holds one.
    pub(super) fn staff_roles(&mut self) {
        for c in self.citizens.values_mut() {
            if c.work.is_none() && c.role.is_some() {
                c.role = None;
            }
        }
        let ids: Vec<BuildingId> = self.buildings.iter().filter(|(_, b)| !b.workers.is_empty()).map(|(id, _)| id).collect();
        for b in ids {
            self.staff_roles_of(b);
        }
    }

    /// A citizen's job title, if they work.
    pub fn role_of(&self, id: CitizenId) -> Option<Role> {
        let c = self.citizens.get(id)?;
        c.work?;
        c.role
    }

    /// "Truck driver at Vantage Freight"; "works at X" before a role is set.
    pub fn job_title(&self, id: CitizenId) -> Option<String> {
        let c = self.citizens.get(id)?;
        let work = self.buildings.get(c.work?)?;
        Some(match c.role {
            Some(r) => format!("{} at {}", r.label(), work.name),
            None => format!("Works at {}", work.name),
        })
    }

    /// `b`'s staff by role: every role of its mix (its jobs), how many
    /// posts and how many are filled, in hiring order; roles held beyond
    /// the mix (a place that shrank) after.
    pub fn staff_lines(&self, b: BuildingId) -> Vec<StaffLine> {
        let Some(bld) = self.buildings.get(b) else { return Vec::new() };
        let place = Workplace::of(bld);
        let mut out: Vec<StaffLine> = roles::staff_mix(place, bld.jobs as usize).into_iter().map(|(role, posts)| StaffLine { role, posts, filled: 0 }).collect();
        for c in bld.workers.iter().filter_map(|c| self.citizens.get(*c)).filter(|c| c.work == Some(b)) {
            let Some(r) = c.role else { continue };
            match out.iter_mut().find(|l| l.role == r) {
                Some(l) => l.filled += 1,
                None => out.push(StaffLine { role: r, posts: 0, filled: 1 }),
            }
        }
        out
    }

    /// `b`'s workers holding `role`.
    pub fn staff_with(&self, b: BuildingId, role: Role) -> Vec<CitizenId> {
        self.buildings.get(b).map_or(Vec::new(), |bld| bld.workers.iter().copied().filter(|c| self.citizens.get(*c).is_some_and(|x| x.work == Some(b) && x.role == Some(role))).collect())
    }
}
