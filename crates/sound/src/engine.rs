//! Explosions sent through a pipe. What stays at the same pitch at any speed, the pipe and the body
//! of the kart, is what tells an engine from a siren.

use crate::signal::{Around, Dice, Filter, Traits, Wander, fade, pace};
use crate::taste::{Layer, Taste};
use crate::{BLOCK, BLOCK_PERIOD, PERIOD, RATE};

/// How a kind of engine sounds. Each kart draws its own values within the margins, so a new vehicle
/// only needs another one of these.
#[derive(Debug, PartialEq)]
pub struct Engine {
    /// When each cylinder fires in a cycle, from 0 to 1.
    pub firing: &'static [f32],
    /// Cycles each second at full revs.
    pub cycles: Around,
    /// The note of the exhaust pipe, in hertz.
    pub pipe: Around,
    /// What rings in the body, in hertz, and how much.
    pub bodies: [(Around, f32); 3],
    /// How bright it is without a push, and what the push adds, in hertz.
    pub brightness: [Around; 2],
    /// The speed at which each gear is at full revs, 1 being the top speed on the road. Karts race
    /// near it, so the last change has to come just below, or it is only heard at the start.
    pub gears: &'static [Around],
    /// Seconds without a push when the gear changes.
    pub change: Around,
    /// Revs at which the clutch lets the kart start.
    pub launch: Around,
    /// Brings the kinds to the same loudness.
    pub level: f32,
}

/// One cylinder, as in a real kart.
pub static SINGLE: Engine = Engine {
    firing: &[0.0],
    cycles: Around::new(62.0, 0.14),
    pipe: Around::new(118.0, 0.14),
    bodies: BODIES,
    brightness: BRIGHTNESS,
    // Few gears, so each change is a wide one.
    gears: &[
        Around::new(0.30, 0.20),
        Around::new(0.56, 0.12),
        Around::new(0.88, 0.05),
        Around::new(1.28, 0.05),
    ],
    change: Around::new(0.16, 0.25),
    launch: Around::new(0.55, 0.3),
    level: 1.0,
};

/// Two cylinders that fire unevenly, lower and rounder.
pub static TWIN: Engine = Engine {
    firing: &[0.0, 0.41],
    cycles: Around::new(43.0, 0.14),
    pipe: Around::new(84.0, 0.14),
    bodies: BODIES,
    brightness: BRIGHTNESS,
    gears: &[
        Around::new(0.26, 0.20),
        Around::new(0.45, 0.12),
        Around::new(0.67, 0.08),
        Around::new(0.91, 0.04),
        Around::new(1.22, 0.05),
    ],
    change: Around::new(0.16, 0.25),
    launch: Around::new(0.52, 0.3),
    level: 1.0,
};

const BODIES: [(Around, f32); 3] = [
    (Around::new(135.0, 0.12), 1.0),
    (Around::new(290.0, 0.12), 0.75),
    (Around::new(610.0, 0.12), 0.5),
];
const BRIGHTNESS: [Around; 2] = [Around::new(500.0, 0.2), Around::new(900.0, 0.2)];

/// How closely an engine tells what its driver does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// For a player who hears nothing but their own kart.
    Exact,
    /// Late and uneven, so that karts that start together do not sound like one.
    Loose,
}

/// What an engine is asked during a block.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Work {
    /// 1 at the top speed on the road.
    pub(crate) speed: f32,
    /// How hard it pushes, from 0 to 1.
    pub(crate) load: f32,
    /// How freely the wheels turn, from 0 to 1.
    pub(crate) slip: f32,
}

/// How a driver differs from a machine.
#[derive(Clone, Copy)]
struct Habits {
    /// Seconds by which the revs follow the kart.
    lag: f32,
    /// How often each second they lift off a little.
    lifts: f32,
}

pub(crate) struct Motor {
    model: &'static Engine,
    dice: Dice,
    cycles: f32,
    brightness: [f32; 2],
    gears: Vec<f32>,
    change: f32,
    launch: f32,
    habits: Option<Habits>,

    gear: usize,
    /// Seconds left without a push, for a new gear and for a driver who lifts off.
    changing: f32,
    lifting: f32,
    blip: f32,
    speed: f32,
    revs: f32,
    load: f32,
    unrest: f32,
    /// How much there is to tell. An engine that holds its revs steps back, less for a player alone.
    news: f32,
    level: Wander,
    colour: Wander,

    phase: f32,
    fired: usize,
    thump: f32,
    blast: f32,
    pops: f32,
    pipe: Vec<f32>,
    at: usize,
    damped: f32,
    bodies: [Filter; 3],
    tone: Filter,
    deep: Filter,
}

impl Motor {
    pub(crate) fn new(model: &'static Engine, answer: Answer, kart: usize) -> Self {
        let mut traits = Traits::of(kart);
        let mut dice = Dice::new(kart as u32 + 100);
        let pipe = traits.draw(model.pipe);
        Self {
            model,
            cycles: traits.draw(model.cycles),
            brightness: model.brightness.map(|part| traits.draw(part)),
            gears: model.gears.iter().map(|gear| traits.draw(*gear)).collect(),
            change: traits.draw(model.change),
            launch: traits.draw(model.launch),
            habits: match answer {
                Answer::Exact => None,
                Answer::Loose => Some(Habits {
                    lag: traits.draw(Around::new(0.45, 0.85)),
                    lifts: traits.draw(Around::new(0.45, 0.45)),
                }),
            },
            gear: 0,
            changing: 0.0,
            lifting: 0.0,
            blip: 0.0,
            speed: 0.0,
            revs: IDLE,
            load: 0.0,
            unrest: 0.0,
            news: 0.0,
            level: Wander::new(dice.seed()),
            colour: Wander::new(dice.seed()),
            phase: 0.0,
            fired: 0,
            thump: 0.0,
            blast: 0.0,
            pops: 0.0,
            pipe: vec![0.0; (RATE as f32 / (2.0 * pipe)) as usize],
            at: 0,
            damped: 0.0,
            bodies: model
                .bodies
                .map(|(hertz, _)| Filter::tuned(traits.draw(hertz), 0.35)),
            tone: Filter::default(),
            // Lower than what the speakers of a television play.
            deep: Filter::tuned(45.0, 1.4),
            dice,
        }
    }

    /// Cycles each second now.
    #[cfg(test)]
    pub(crate) fn pitch(&self) -> f32 {
        self.revs * self.cycles
    }

    pub(crate) fn play(&mut self, work: Work, taste: &Taste, out: &mut [f32; BLOCK]) {
        self.drive(work);
        let life = taste[Layer::Life];
        let wander = 10.0_f32.powf(0.15 * life * self.level.step());
        let held = match self.habits {
            None => 0.85,
            Some(_) => 0.55,
        };
        let level = self.model.level * wander * (held + (1.0 - held) * self.news);
        let [dull, bright] = self.brightness;
        // The ear follows how clear the revs are better than how low they are.
        let colour =
            taste[Layer::Tone] * (0.4 + 0.9 * self.revs) * (1.0 + 0.4 * life * self.colour.step());
        self.tone.tune((dull + bright * self.load) * colour, 1.2);
        for sample in out {
            *sample = self.explode() * level;
        }
    }

    /// Chooses the gear and the revs.
    fn drive(&mut self, Work { speed, load, slip }: Work) {
        let chance = |dice: &mut Dice, each_second: f32| dice.unit() < each_second * BLOCK_PERIOD;
        self.speed = match self.habits {
            // Wheels that spin are heard at once.
            Some(habits) if slip <= 0.0 => self.speed + (speed - self.speed) * pace(habits.lag),
            _ => speed,
        };
        let speed = self.speed;
        self.lifting -= BLOCK_PERIOD;
        if let Some(habits) = self.habits
            && speed > 0.3
            && chance(&mut self.dice, habits.lifts)
        {
            self.lifting = 0.12 + 0.25 * self.dice.unit();
        }

        self.changing -= BLOCK_PERIOD;
        if self.gear + 1 < self.gears.len() && speed > self.gears[self.gear] * 0.97 {
            self.gear += 1;
            self.changing = self.change;
        } else if self.gear > 0 && speed < self.gears[self.gear - 1] * 0.82 {
            self.gear -= 1;
            self.changing = 0.6 * self.change;
        }

        let is_lifting = self.lifting > 0.0;
        let push = match (self.changing > 0.0, is_lifting) {
            (true, _) => 0.05,
            (_, true) => load * 0.25,
            _ => load,
        };
        if self.load > 0.5 && push < 0.2 && self.pops < 0.05 && self.dice.unit() < 0.02 {
            self.pops = 1.0;
        }
        self.load += (push - self.load) * pace(0.05);

        // Drivers try their engine while they wait, each in their own time.
        if speed < STOPPED && chance(&mut self.dice, 1.3) {
            self.blip = 0.25 + 0.35 * self.dice.unit();
        }
        self.blip -= self.blip * pace(0.16);
        self.unrest += (self.dice.noise() * 2.2 - self.unrest) * pace(0.35);

        let clutch = match self.gear {
            0 if speed > STOPPED => self.launch,
            _ => IDLE,
        };
        let lift = if is_lifting { 0.16 } else { 0.0 };
        let revs = (speed / self.gears[self.gear]).max(clutch) + self.blip + 0.14 * slip - lift
            + 0.06 * self.unrest;
        let revs = revs.clamp(0.6 * IDLE, 1.3);
        let rising = revs > self.revs;
        self.revs += (revs - self.revs) * pace(if rising { 0.07 } else { 0.10 });

        let news = (9.0 * (revs - self.revs).abs() + 0.7 * slip + self.pops).min(1.0);
        let rising = news > self.news;
        self.news += (news - self.news) * pace(if rising { 0.08 } else { 1.6 });
    }

    fn explode(&mut self) -> f32 {
        self.phase += self.revs * self.cycles * PERIOD;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.fired = 0;
        }
        if let Some(moment) = self.model.firing.get(self.fired)
            && self.phase >= *moment
        {
            self.fired += 1;
            self.fire();
        }
        // An explosion lasts as long at any revs, which a note does not.
        self.thump *= THUMP;
        self.blast *= BLAST;
        let x = 0.8 * self.thump + 0.9 * self.blast * self.dice.noise();

        self.damped += (self.pipe[self.at] - self.damped) * 0.22;
        let x = x - 0.62 * self.damped;
        self.pipe[self.at] = x;
        self.at = (self.at + 1) % self.pipe.len();

        let bodies = self.bodies.iter_mut().zip(&self.model.bodies);
        let rung: f32 = bodies.map(|(body, (_, level))| body.band(x) * level).sum();
        let sound = self.tone.low(0.35 * x + rung);
        let sound = sound - self.deep.low(sound);
        sound / (1.0 + sound.abs())
    }

    fn fire(&mut self) {
        let is_weak = self.load < 0.3 && self.dice.unit() < 0.25;
        let strength = if is_weak { 0.35 } else { 1.0 };
        let share = 0.3 + 0.7 * self.load;
        self.thump = share * strength * (1.0 + 0.3 * self.dice.noise());
        self.blast = self.thump * (0.5 + 0.5 * self.load) * (1.0 + 0.4 * self.dice.noise());
        if self.pops > 0.05 && self.dice.unit() < 0.35 {
            self.blast += 0.9 * self.pops;
            self.pops *= 0.55;
        }
        // No two cycles last as long.
        self.phase += 0.018 * self.dice.unit();
    }
}

const IDLE: f32 = 0.17;
/// Under this speed, a kart waits.
const STOPPED: f32 = 0.02;
const THUMP: f32 = fade(0.0028);
const BLAST: f32 = fade(0.0065);

#[cfg(test)]
mod tests {
    use super::*;

    const FAST: Work = Work {
        speed: 1.0,
        load: 0.8,
        slip: 0.0,
    };

    /// The pitch at each block of a start in a straight line, all karts together.
    fn start(motor: &mut Motor, seconds: f32) -> Vec<f32> {
        let mut out = [0.0; BLOCK];
        let blocks = 0..(seconds / BLOCK_PERIOD) as usize;
        let pitch = blocks.map(|block| {
            let speed = (block as f32 * BLOCK_PERIOD / 2.0).min(1.0);
            motor.play(Work { speed, ..FAST }, &Taste::NEUTRAL, &mut out);
            assert!(out.iter().all(|x| x.abs() < 3.0));
            motor.pitch()
        });
        pitch.collect()
    }

    fn after(path: &[f32], seconds: f32) -> &[f32] {
        &path[(seconds / BLOCK_PERIOD) as usize..]
    }

    #[test]
    fn gears_break_the_rise_of_the_pitch() {
        for model in [&SINGLE, &TWIN] {
            let mut motor = Motor::new(model, Answer::Exact, 0);
            let path = start(&mut motor, 2.0);
            let mut top = 0.0_f32;
            let drops = path.iter().filter(|pitch| {
                let fell = **pitch < 0.92 * top;
                top = if fell { **pitch } else { top.max(**pitch) };
                fell
            });
            let drops = drops.count();
            let some: Vec<_> = path.iter().step_by(60).map(|p| p.round()).collect();
            assert!(drops >= model.gears.len() - 1, "{drops} drops: {some:?}");
            assert_eq!(motor.gear, model.gears.len() - 1);
            for _ in 0..1000 {
                motor.play(
                    Work { speed: 0.0, ..FAST },
                    &Taste::NEUTRAL,
                    &mut [0.0; BLOCK],
                );
            }
            assert_eq!(motor.gear, 0);
        }
    }

    #[test]
    fn a_corner_changes_gear_and_the_change_is_heard() {
        for (model, kart) in [&SINGLE, &TWIN]
            .into_iter()
            .flat_map(|m| (0..10).map(move |k| (m, k)))
        {
            let mut motor = Motor::new(model, Answer::Exact, kart);
            let mut run = |speed: f32, seconds: f32| {
                let blocks = 0..(seconds / BLOCK_PERIOD) as usize;
                let played = blocks.map(|_| {
                    let mut out = [0.0; BLOCK];
                    let work = Work { speed, ..FAST };
                    motor.play(work, &Taste::NEUTRAL, &mut out);
                    let power = out.iter().map(|x| x * x).sum::<f32>();
                    (motor.gear, motor.changing > 0.0, power)
                });
                played.collect::<Vec<_>>()
            };
            let top = model.gears.len() - 1;
            run(0.97, 3.0);
            assert!(run(0.97, 3.0).iter().all(|(gear, ..)| *gear == top));
            assert_eq!(run(0.65, 1.0).last().unwrap().0, top - 1);
            let out_of_it = run(0.97, 1.0);
            assert_eq!(out_of_it.last().unwrap().0, top);
            let mean = |is_changing: bool| {
                let part = out_of_it.iter().filter(|(_, c, _)| *c == is_changing);
                let (sum, count) = part.fold((0.0, 0), |(s, n), (.., p)| (s + p, n + 1));
                sum / count as f32
            };
            assert!(mean(true) < 0.6 * mean(false), "kart {kart} of {model:?}");
        }
    }

    #[test]
    fn every_engine_is_as_loud() {
        for model in [&TWIN, &SINGLE] {
            let level = (0..10).map(|kart| {
                let mut motor = Motor::new(model, Answer::Exact, kart);
                let (mut sum, blocks) = (0.0, 6000);
                for block in 0..blocks {
                    let speed = block as f32 / blocks as f32;
                    let work = Work {
                        speed,
                        load: 1.0,
                        slip: 0.0,
                    };
                    let mut out = [0.0; BLOCK];
                    motor.play(work, &Taste::NEUTRAL, &mut out);
                    sum += out.iter().map(|x| x * x).sum::<f32>();
                }
                (sum / (blocks * BLOCK) as f32).sqrt()
            });
            let level = level.sum::<f32>() / 10.0;
            assert!((0.115..0.145).contains(&level), "{level} for {model:?}");
        }
    }

    #[test]
    fn karts_that_start_together_do_not_sound_like_one() {
        let paths: Vec<_> = (0..10)
            .map(|kart| {
                let model = if kart % 2 == 0 { &TWIN } else { &SINGLE };
                start(&mut Motor::new(model, Answer::Loose, kart), 6.0)
            })
            .collect();
        let mean = |path: &[f32]| path.iter().sum::<f32>() / path.len() as f32;
        let mut held: Vec<_> = paths.iter().map(|path| mean(after(path, 4.0))).collect();
        held.sort_by(f32::total_cmp);
        assert!(held[9] > 1.5 * held[0], "{held:?}");
        assert!(held.windows(2).all(|two| two[1] - two[0] < 12.0));
    }

    #[test]
    fn a_player_alone_hears_what_they_do() {
        let mut out = [0.0; BLOCK];
        let mut motor = Motor::new(&TWIN, Answer::Exact, 3);
        start(&mut motor, 4.0);
        let fast = motor.pitch();
        for _ in 0..(0.3 / BLOCK_PERIOD) as usize {
            motor.play(
                Work {
                    speed: 0.85,
                    ..FAST
                },
                &Taste::NEUTRAL,
                &mut out,
            );
        }
        assert!(motor.pitch() < 0.97 * fast);
    }
}
