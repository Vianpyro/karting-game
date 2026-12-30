//! What one kart did at every tick of the race.

use std::ops::Range;

use bevy::math::Vec3;
use bevy::prelude::Resource;
use input::{Button, DriveInput, Pedal};
use replay::{Recording, Timeline};
use sim::{KartId, Motion, Race};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub clock: f32,
    pub laps: i32,
    pub distance: f32,
    pub position: Vec3,
    pub speed: f32,
    /// Between where the kart points and where it goes, in degrees. Positive to the right.
    pub slip: f32,
    pub steer: f32,
    pub pedal: Pedal,
    pub drift: Button,
    /// Seconds.
    pub charge: f32,
    pub boost: f32,
    /// From the middle of the road.
    pub offset: f32,
    /// Above the road.
    pub height: f32,
}

impl Sample {
    pub fn read(race: &Race, id: KartId, input: DriveInput) -> Option<Self> {
        let kart = race.kart(id)?;
        let (body, progress) = (kart.body(), kart.progress());
        let place = race.track().place(body.position, progress.distance);
        Some(Self {
            clock: race.clock(),
            laps: progress.laps,
            distance: progress.distance,
            position: body.position,
            speed: body.speed(),
            slip: slip(body),
            steer: input.steer.get(),
            pedal: input.pedal,
            drift: input.drift,
            charge: match kart.motion() {
                Motion::Drifting { charge, .. } => charge.seconds(),
                _ => 0.0,
            },
            boost: kart.boost_left(race.tick()),
            offset: place.offset,
            height: place.height,
        })
    }
}

/// Below this speed the direction of the movement says nothing.
const MOVING: f32 = 1.0;

pub(crate) fn slip(body: &sim::Body) -> f32 {
    let facing = body.facing();
    let across = facing.x * body.velocity.z - facing.z * body.velocity.x;
    if body.velocity.length() < MOVING {
        0.0
    } else {
        across.atan2(body.speed()).to_degrees()
    }
}

#[derive(Debug, Default, Resource)]
pub struct Telemetry {
    kart: Option<KartId>,
    /// One after each tick of the recording.
    samples: Vec<Sample>,
}

impl Telemetry {
    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Adds the last tick, or reads the whole race again when more than that is missing.
    pub fn follow(&mut self, race: &Race, recording: &Recording, kart: KartId) {
        let (tick, recorded) = (race.tick().count() as usize, recording.len());
        if self.kart != Some(kart) || self.samples.len() > recorded {
            self.samples.clear();
            self.kart = Some(kart);
        }
        if tick == 0 && recorded == 0 {
            return;
        }
        // Driven, and not played again: only this tick is new.
        if tick == recorded && self.samples.len() + 1 >= tick {
            self.samples.truncate(tick - 1);
            self.add(race, recording, tick - 1);
        } else if self.samples.len() < recorded {
            self.samples.clear();
            let (mut again, _) = Timeline::open(recording.clone());
            while again.replay().is_some() {
                self.add(again.race(), recording, again.tick() - 1);
            }
        }
    }

    fn add(&mut self, race: &Race, recording: &Recording, tick: usize) {
        if let Some(kart) = self.kart {
            let input = recording.inputs(tick).get(kart.index());
            let input = input.copied().unwrap_or_default();
            self.samples.extend(Sample::read(race, kart, input));
        }
    }

    /// The samples of each lap that was started, in order.
    pub fn laps(&self) -> Vec<Range<usize>> {
        let mut laps = Vec::new();
        let mut from = 0;
        for lap in self.samples.chunk_by(|a, b| a.laps == b.laps) {
            let range = from..from + lap.len();
            from = range.end;
            if lap[0].laps >= 0 {
                laps.push(range);
            }
        }
        laps
    }

    /// As text, for a spreadsheet.
    pub fn to_csv(&self) -> String {
        let mut text = String::from(
            "clock_s,lap,distance_m,x_m,y_m,z_m,speed_m_s,slip_deg,steer,pedal,drift,charge_s,boost_s,offset_m,height_m\n",
        );
        for s in &self.samples {
            let pedal = match s.pedal {
                Pedal::Coast => "coast",
                Pedal::Accelerate => "accelerate",
                Pedal::Brake => "brake",
            };
            let drift = match s.drift {
                Button::Up => 0,
                Button::Down => 1,
            };
            let Vec3 { x, y, z } = s.position;
            text += &format!(
                "{:.4},{},{:.3},{x:.3},{y:.3},{z:.3},{:.3},{:.2},{:.3},{pedal},{drift},{:.3},{:.3},{:.3},{:.3}\n",
                s.clock,
                s.laps + 1,
                s.distance,
                s.speed,
                s.slip,
                s.steer,
                s.charge,
                s.boost,
                s.offset,
                s.height,
            );
        }
        text
    }
}

/// Seconds gained on `reference` since the start of the lap, at each distance of `lap`. Negative
/// when slower.
pub fn gained(lap: &[Sample], reference: &[Sample]) -> Vec<(f32, f32)> {
    let (Some(start), Some(first)) = (lap.first(), reference.first()) else {
        return Vec::new();
    };
    let mut after = 0;
    let mut gains = Vec::new();
    for sample in lap {
        while reference
            .get(after)
            .is_some_and(|r| r.distance < sample.distance)
        {
            after += 1;
        }
        let (Some(to), Some(from)) = (
            reference.get(after),
            after.checked_sub(1).and_then(|i| reference.get(i)),
        ) else {
            continue;
        };
        let share = (sample.distance - from.distance) / (to.distance - from.distance);
        let then = from.clock + (to.clock - from.clock) * share - first.clock;
        gains.push((sample.distance, then - (sample.clock - start.clock)));
    }
    gains
}

#[cfg(test)]
mod tests {
    use input::Steer;
    use replay::Setup;
    use sim::{GridSize, Tuning};

    use super::*;

    fn timeline(karts: usize) -> Option<Timeline> {
        let house = include_str!("../../../../tracks/house.toml");
        let setup = Setup::new(
            house,
            GridSize::new(karts)?,
            Tuning::default(),
            sim::Items::PutAway,
        )
        .ok()?;
        Some(Timeline::new(setup))
    }

    const GO: DriveInput = DriveInput {
        steer: Steer::STRAIGHT,
        pedal: Pedal::Accelerate,
        drift: Button::Up,
        item: None,
        driving: input::DrivingMode::Automatic,
    };

    #[test]
    fn following_adds_ticks_and_repairs_gaps() {
        let mut timeline = timeline(2).unwrap();
        let kart = timeline.race().grid().karts().nth(1).unwrap();
        let mut live = Telemetry::default();
        live.follow(timeline.race(), timeline.recording(), kart);
        assert!(live.samples().is_empty());
        for _ in 0..500 {
            timeline.drive(&[GO; 2], &[]);
            live.follow(timeline.race(), timeline.recording(), kart);
        }
        live.follow(timeline.race(), timeline.recording(), kart);
        assert_eq!(live.samples().len(), 500, "the same tick is added once");
        let mut late = Telemetry::default();
        late.follow(timeline.race(), timeline.recording(), kart);
        assert_eq!(late.samples(), live.samples());

        // Going back changes nothing, driving from there does.
        timeline.seek(200);
        live.follow(timeline.race(), timeline.recording(), kart);
        assert_eq!(live.samples().len(), 500);
        timeline.replay();
        live.follow(timeline.race(), timeline.recording(), kart);
        assert_eq!(live.samples(), late.samples());
        timeline.seek(200);
        timeline.drive(&[DriveInput::default(); 2], &[]);
        live.follow(timeline.race(), timeline.recording(), kart);
        assert_eq!(live.samples().len(), 201);
        assert_eq!(live.samples()[..200], late.samples()[..200]);
        assert_eq!(live.samples()[200].pedal, Pedal::Coast);

        let other = timeline.race().grid().karts().next().unwrap();
        live.follow(timeline.race(), timeline.recording(), other);
        assert_eq!(live.samples().len(), 201);
        assert_ne!(live.samples()[0].position, late.samples()[0].position);
        assert_eq!(live.to_csv().lines().count(), 202);
        live.clear();
        assert!(live.samples().is_empty());
    }

    fn at(clock: f32, laps: i32, distance: f32) -> Sample {
        Sample {
            clock,
            laps,
            distance,
            position: Vec3::ZERO,
            speed: 0.0,
            slip: 0.0,
            steer: 0.0,
            pedal: Pedal::Coast,
            drift: Button::Up,
            charge: 0.0,
            boost: 0.0,
            offset: 0.0,
            height: 0.0,
        }
    }

    #[test]
    fn laps_start_at_the_line() {
        let telemetry = Telemetry {
            kart: None,
            samples: [-1, -1, 0, 0, 0, 1].map(|lap| at(0.0, lap, 0.0)).into(),
        };
        assert_eq!(telemetry.laps(), [2..5, 5..6]);
    }

    #[test]
    fn two_laps_are_compared_at_the_same_distance() {
        let reference: Vec<_> = (0..=10).map(|i| at(i as f32, 0, i as f32 * 10.0)).collect();
        let faster: Vec<_> = (0..=10)
            .map(|i| at(50.0 + i as f32 * 0.5, 1, i as f32 * 10.0))
            .collect();
        let gains = gained(&faster, &reference);
        assert_eq!(gains.last(), Some(&(100.0, 5.0)));
        assert_eq!(gained(&reference, &faster).last(), Some(&(100.0, -5.0)));
        assert_eq!(gained(&[at(0.0, 0, 15.0)], &reference), [(15.0, 1.5)]);
        assert!(gained(&[], &reference).is_empty());
        assert!(gained(&reference, &[]).is_empty());
    }

    #[test]
    fn slip_is_positive_when_sliding_to_the_right() {
        let timeline = timeline(1).unwrap();
        let mut body = *timeline.race().karts().next().unwrap().1.body();
        assert_eq!(slip(&body), 0.0);
        let facing = body.facing();
        let right = Vec3::new(-facing.z, 0.0, facing.x);
        body.velocity = right * 0.3;
        assert_eq!(slip(&body), 0.0, "too slow to have a direction");
        body.velocity = (facing + right) * 10.0;
        assert!((slip(&body) - 45.0).abs() < 0.01);
        body.velocity = (facing - right) * 10.0;
        assert!((slip(&body) + 45.0).abs() < 0.01);
    }

    #[test]
    fn the_charge_of_a_drift_grows_until_it_ends() {
        let mut timeline = timeline(1).unwrap();
        let kart = timeline.race().grid().karts().next().unwrap();
        let mut telemetry = Telemetry::default();
        let drift = DriveInput {
            steer: Steer::new(1.0),
            drift: Button::Down,
            ..GO
        };
        for tick in 0..620 {
            timeline.drive(&[if tick < 560 { GO } else { drift }], &[]);
            telemetry.follow(timeline.race(), timeline.recording(), kart);
        }
        let charges: Vec<_> = telemetry.samples().iter().map(|s| s.charge).collect();
        assert_eq!(charges[..560].iter().sum::<f32>(), 0.0);
        assert!(
            charges[619] > charges[600] && charges[600] > 0.0,
            "{charges:?}"
        );
    }
}
