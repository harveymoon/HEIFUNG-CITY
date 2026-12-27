//! Where each car is drawn after a step: its pose on its lane.

use super::*;

/// [r47-small] The most a vehicle goes to the side for each meter on, as it changes lanes at a
/// crawl (`GLIDE_MIN`).
const MOST_ASLANT: f32 = 0.7;
/// [r47-small] The most a wandering driver goes to the side for each meter on. (By the clock,
/// one who crawled along in a queue swung about on the spot, and stood askew.)
const WANDERS: f32 = 0.1;

impl Traffic {
    /// Positions and headings after a substep: lane, lane-change drift,
    /// weave, long vehicles swinging wide, stunts. Records the pose for
    /// drawing (`Car::pose_at`).
    pub(super) fn place_cars(&mut self, dt: f32) {
        for car in self.cars.values_mut() {
            if car.drive.poses.is_empty() {
                car.drive.poses.push((car.pos, car.heading));
            }
            if let Some(mut st) = car.drive.stunt {
                // In a show, or at work off the lanes.
                let half = car.length() * 0.5;
                (car.pos, car.heading, car.v) = step_stunt(&mut st, &mut car.drive.path, (car.pos, car.heading), half, dt);
                car.drive.stunt = Some(st);
                car.drive.poses.push((car.pos, car.heading));
                continue;
            }
            let lane_id = car.route[car.idx];
            if car.drive.lane == Some(lane_id) {
                car.drive.on_lane += dt;
            } else {
                car.drive.lane = Some(lane_id);
                car.drive.on_lane = 0.0;
            }
            let lane = &self.net.lanes[lane_id as usize];
            let (p, d) = lane.point_at(car.s);
            let right = Vec2::new(-d.y, d.x);
            // A wandering driver: a slow drift and a quicker twitch.
            let amp = car.drive.profile.weave_amplitude();
            let drifts = if amp > 0.0 && car.v > 1.0 && !car.crashed() {
                let t = car.age * 0.45 + car.drive.profile.phase * 37.0;
                amp * (0.75 * (t * 0.9).sin() + 0.25 * (t * 2.3 + 1.7).sin())
            } else {
                0.0
            };
            let most = WANDERS * car.v * dt;
            let weave = car.drive.weave + (drifts - car.drive.weave).clamp(-most, most);
            car.drive.weave = weave;
            // [emergency] Plus an off-law move's swing out of the lane.
            let mut side = car.lateral + weave + car.drive.offlaw.side + car.drive.dodge;
            if lane.is_connector() && lane.turn != 0 {
                let swing = car.swing();
                if swing > 0.0 {
                    let k = (car.s / lane.length.max(0.1)).clamp(0.0, 1.0);
                    side -= lane.turn as f32 * swing * (k * std::f32::consts::PI).sin();
                }
            }
            car.pos = p + right * side;
            // [r47-small] It points the way it goes: along its lane, and across by as much as it
            // has gone to the side on the way (whatever for). One that stands stays as it is.
            let (on, across) = (car.v * dt, side - car.drive.side.replace(side).unwrap_or(side));
            if on > 0.1 {
                car.drive.slant = (across / on).clamp(-MOST_ASLANT, MOST_ASLANT).atan();
            }
            car.heading = d.y.atan2(d.x) + car.drive.slant;
            car.drive.poses.push((car.pos, car.heading));
        }
    }
}
