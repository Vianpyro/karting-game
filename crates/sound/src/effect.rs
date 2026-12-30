//! Sounds that begin and end. Each has several recipes, never used twice in a row, and none comes
//! out the same twice.

use std::f32::consts::TAU;

use crate::PERIOD;
use crate::signal::{Dice, Filter};
use crate::taste::Layer;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Lasts this many seconds.
    Boost(f32),
    /// From 0, a touch, to 1.
    Hit(f32),
    Landing,
    Fall,
    /// Back on the road after a fall.
    Return,
    /// Each second before the start.
    Count,
    Go,
    /// Another lap begins.
    Lap,
    LastLap,
    Finish(Finish),
    Trick(Trick),
    /// In the menu.
    Menu(Touch),
}

/// What the boxes of the road give.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trick {
    /// A box is opened.
    Opened,
    /// What was in it is known.
    Drawn,
    /// A brick leaves.
    Thrown,
    /// A bubble surrounds a kart.
    Blown,
    Popped,
    /// A brick was met.
    SpunOut,
}

/// What the menu answers to a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// Goes to something else.
    Move,
    Press,
    Back,
    /// A race is asked for.
    Start,
    /// This cannot be pressed.
    Refused,
}

/// How a race ended for a driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    First,
    /// Second or third.
    Podium,
    Middle,
    Last,
}

/// Bars struck one after the other: when, in hertz, and how long each one rings.
type Tune = &'static [(f32, f32, f32)];

const LAP: Tune = &[(0.0, 329.6, 0.16), (0.13, 440.0, 0.30)];
const DRAWN: Tune = &[(0.0, 554.4, 0.07), (0.07, 740.0, 0.12)];
/// Pressing, unlike the other laps.
const LAST_LAP: Tune = &[
    (0.0, 440.0, 0.08),
    (0.10, 440.0, 0.08),
    (0.20, 440.0, 0.08),
    (0.32, 659.3, 0.38),
];

impl Finish {
    fn tune(self) -> Tune {
        match self {
            // Climbs, then the whole chord.
            Self::First => &[
                (0.0, 220.0, 0.15),
                (0.12, 277.2, 0.15),
                (0.24, 329.6, 0.15),
                (0.36, 440.0, 0.22),
                (0.60, 329.6, 0.14),
                (0.74, 440.0, 0.45),
                (0.74, 554.4, 0.45),
                (0.74, 659.3, 0.45),
            ],
            Self::Podium => &[
                (0.0, 277.2, 0.15),
                (0.13, 329.6, 0.15),
                (0.28, 440.0, 0.38),
                (0.28, 554.4, 0.38),
            ],
            Self::Middle => &[(0.0, 329.6, 0.18), (0.18, 277.2, 0.18), (0.36, 329.6, 0.34)],
            // Down, and lower than where it began.
            Self::Last => &[
                (0.0, 293.7, 0.16),
                (0.18, 261.6, 0.16),
                (0.36, 220.0, 0.18),
                (0.60, 146.8, 0.40),
            ],
        }
    }
}

impl Effect {
    const KINDS: usize = 24;

    fn kind(self) -> usize {
        match self {
            Self::Boost(_) => 0,
            Self::Hit(_) => 1,
            Self::Landing => 2,
            Self::Fall => 3,
            Self::Return => 4,
            Self::Count => 5,
            Self::Go => 6,
            Self::Lap => 7,
            Self::LastLap => 8,
            Self::Finish(finish) => 9 + finish as usize,
            Self::Menu(touch) => 13 + touch as usize,
            Self::Trick(trick) => 18 + trick as usize,
        }
    }

    fn recipes(self) -> usize {
        match self {
            Self::Hit(_) => 5,
            Self::Boost(_) | Self::Landing | Self::Fall => 3,
            Self::Return => 2,
            // Players press on the first two and learn what the others mean, so they never change.
            Self::Count | Self::Go | Self::Lap | Self::LastLap | Self::Finish(_) => 1,
            // What is heard at each press is recognised, and only its colour changes.
            Self::Menu(_) | Self::Trick(_) => 1,
        }
    }

    fn varies(self) -> bool {
        self.recipes() > 1 || matches!(self, Self::Menu(_) | Self::Trick(_))
    }

    fn seconds(self) -> f32 {
        match self {
            Self::Boost(seconds) => seconds + BOOST_END,
            Self::Hit(_) => 0.6,
            Self::Landing => 0.5,
            Self::Fall => FALL,
            Self::Return => 0.6,
            Self::Count => 0.9,
            Self::Go => 1.6,
            Self::Lap => lasting(LAP),
            Self::LastLap => lasting(LAST_LAP),
            Self::Finish(finish) => lasting(finish.tune()),
            Self::Menu(_) => TOUCH,
            Self::Trick(Trick::SpunOut) => 1.0,
            Self::Trick(_) => TRICK,
        }
    }
}

/// Until its last bars are 40 dB down.
fn lasting(tune: Tune) -> f32 {
    let ends = tune.iter().map(|(from, _, seconds)| from + 4.6 * seconds);
    ends.fold(0.0, f32::max)
}

const BOOST_END: f32 = 0.5;
const FALL: f32 = 1.1;
const TOUCH: f32 = 0.14;
const TRICK: f32 = 0.45;

/// Chooses the recipes.
pub(crate) struct Deck {
    dice: Dice,
    last: [Option<usize>; Effect::KINDS],
}

impl Deck {
    pub(crate) fn new(seed: u32) -> Self {
        Self {
            dice: Dice::new(seed),
            last: [None; Effect::KINDS],
        }
    }

    fn draw(&mut self, effect: Effect) -> usize {
        let recipes = effect.recipes();
        let drawn = (self.dice.unit() * recipes as f32) as usize % recipes;
        let last = &mut self.last[effect.kind()];
        let drawn = if *last == Some(drawn) {
            (drawn + 1) % recipes
        } else {
            drawn
        };
        *last = Some(drawn);
        drawn
    }

    /// `wait` seconds from now.
    pub(crate) fn play(&mut self, effect: Effect, wait: f32) -> Voice {
        let recipe = self.draw(effect);
        let varies = effect.varies();
        let dice = &mut self.dice;
        let mut about = |share: f32| {
            let moved = share * dice.noise();
            if varies { 1.0 + moved } else { 1.0 }
        };
        Voice {
            effect,
            recipe,
            level: about(0.15),
            pitch: about(0.12),
            luck: [dice.unit(), dice.unit()],
            at: -wait,
            phase: 0.0,
            first: Filter::default(),
            second: Filter::default(),
            dice: Dice::new(dice.seed()),
        }
    }
}

pub(crate) struct Voice {
    effect: Effect,
    recipe: usize,
    level: f32,
    pitch: f32,
    /// What else differs from one time to the next.
    luck: [f32; 2],
    /// Seconds since it began.
    at: f32,
    phase: f32,
    first: Filter,
    second: Filter,
    dice: Dice,
}

/// Strikes at `from`, then fades to a third in `seconds`.
fn blow(t: f32, from: f32, seconds: f32) -> f32 {
    if t < from {
        return 0.0;
    }
    ((t - from) * 900.0).min(1.0) * (-(t - from) / seconds).exp()
}

/// The bars of the countdown, several at once.
fn bars(t: f32, tune: Tune) -> f32 {
    let struck = tune.iter().filter(|(from, ..)| t >= *from);
    let bars = struck.map(|(from, hertz, seconds)| {
        let turns = hertz * (t - from);
        let note = (turns * TAU).sin() * blow(t, *from, *seconds);
        0.45 * note + 0.12 * (4.0 * turns * TAU).sin() * blow(t, *from, 0.021)
    });
    bars.sum()
}

impl Voice {
    pub(crate) fn layer(&self) -> Layer {
        Layer::of(self.effect)
    }

    pub(crate) fn is_over(&self) -> bool {
        self.at > self.effect.seconds()
    }

    pub(crate) fn next(&mut self) -> f32 {
        let t = self.at;
        self.at += PERIOD;
        if t < 0.0 || self.is_over() {
            return 0.0;
        }
        let sound = match self.effect {
            Effect::Boost(seconds) => self.boost(t, seconds),
            Effect::Hit(force) => self.hit(t) * (0.25 + 0.75 * force),
            Effect::Landing => self.landing(t),
            Effect::Fall => self.fall(t),
            Effect::Return => self.back(t),
            Effect::Count => self.bar(t, 220.0, 0.17),
            Effect::Go => self.bar(t, 329.6, 0.33),
            Effect::Lap => bars(t, LAP),
            Effect::LastLap => bars(t, LAST_LAP),
            Effect::Finish(finish) => bars(t, finish.tune()),
            Effect::Trick(trick) => self.trick(t, trick),
            Effect::Menu(touch) => self.touch(t, touch) * (1.0 - t / TOUCH),
        };
        sound * self.level
    }

    fn tone(&mut self, hertz: f32) -> f32 {
        self.phase = (self.phase + hertz * self.pitch * PERIOD).fract();
        (self.phase * TAU).sin()
    }

    /// Noise around a frequency, and what is under it.
    fn air(&mut self, hertz: f32, damping: f32, level: f32) -> (f32, f32) {
        let x = self.dice.noise() * level;
        self.first.tune(hertz * self.pitch, damping);
        self.first.split(x)
    }

    fn boost(&mut self, t: f32, seconds: f32) -> f32 {
        let end = (1.0 - ((t - seconds) / BOOST_END).clamp(0.0, 1.0)).powi(2);
        let (sound, swell) = match self.recipe {
            // Two breaths, the second one stronger.
            0 => {
                let second = 0.10 + 0.05 * self.luck[0];
                let (low, band) = self.air(300.0 + 650.0 * (-1.6 * t).exp(), 0.6, 1.0);
                let held = ((t - second) / 0.06).clamp(0.0, 1.0);
                let sound = 0.6 * low + 0.8 * band + 0.3 * self.tone(74.0);
                (sound, 0.8 * blow(t, 0.0, 0.05) + held)
            }
            // A small turbine that flutters as it gives up.
            1 => {
                let beat = (t * (13.0 + 8.0 * self.luck[0]) * TAU).sin();
                let flutter = 1.0 - 0.45 * (t / seconds).min(1.0) * (0.5 + 0.5 * beat);
                let (_, band) = self.air(380.0 + 420.0 * (t / 0.25).min(1.0), 0.35, 1.0);
                let sound = 1.5 * band + 0.3 * self.tone(56.0);
                (sound, (t / 0.12).min(1.0) * flutter)
            }
            // One long breath.
            _ => {
                let open = (t / 0.12).min(1.0) * (-2.2 * (t - 0.12).max(0.0)).exp();
                let (low, band) = self.air(260.0 + 900.0 * open, 0.7, 1.0);
                let body = self.tone(62.0 + 40.0 * (-3.0 * t).exp());
                (
                    0.7 * low + 0.7 * band + 0.35 * body,
                    (t / 0.09).min(1.0).powi(2),
                )
            }
        };
        self.second.tune(1350.0, 1.3);
        self.second.low(sound) * swell * end
    }

    fn trick(&mut self, t: f32, trick: Trick) -> f32 {
        let end = (1.0 - t / TRICK).max(0.0);
        match trick {
            // Paper that tears, over a lid that jumps.
            Trick::Opened => {
                let tears = 0.6 + 0.4 * (t * 47.0 * TAU).sin();
                let paper = self.air(1500.0 + 1600.0 * t, 0.5, 1.0).1 * blow(t, 0.0, 0.07) * tears;
                1.3 * paper + 0.5 * self.tone(170.0) * blow(t, 0.02, 0.03)
            }
            Trick::Drawn => 0.9 * bars(t, DRAWN) * end,
            Trick::Thrown => {
                let swell = (t / 0.05).min(1.0) * (-9.0 * t).exp();
                1.9 * self.air(300.0 + 1500.0 * (-7.0 * t).exp(), 0.35, 1.0).1 * swell
            }
            // A drop that goes up.
            Trick::Blown => {
                let wet = self.tone(210.0 + 900.0 * t.min(0.22));
                0.5 * wet * (t / 0.02).min(1.0) * end.powi(2)
            }
            Trick::Popped => {
                let skin = self.air(2100.0, 0.5, 1.0).1 * blow(t, 0.0, 0.012);
                2.2 * skin + 0.6 * self.tone(520.0 * (-14.0 * t).exp() + 90.0) * blow(t, 0.0, 0.05)
            }
            // Wheels that turn round twice.
            Trick::SpunOut => {
                let turns = 0.65 + 0.35 * (2.0 * t * TAU).cos();
                let squeal = self.tone(690.0 - 260.0 * t + 40.0 * turns);
                let rubber = self.air(900.0 - 350.0 * t, 0.3, 1.0).1;
                let clack = 1.6 * blow(t, 0.0, 0.02) * self.dice.noise();
                let turns = turns * (t / 0.01).min(1.0);
                (0.16 * squeal + 1.1 * rubber) * turns * (1.0 - t).powi(2) + 0.4 * clack
            }
        }
    }

    fn hit(&mut self, t: f32) -> f32 {
        let [luck, other] = self.luck;
        match self.recipe {
            // A hollow shell of plastic.
            0 => {
                let x = self.dice.noise() * blow(t, 0.0, 0.010);
                self.first.tune((270.0 + 90.0 * luck) * self.pitch, 0.10);
                self.second.tune((520.0 + 200.0 * other) * self.pitch, 0.14);
                let shell = 3.2 * self.first.band(x) + 1.8 * self.second.band(x);
                shell + 0.6 * self.tone(82.0) * blow(t, 0.0, 0.05)
            }
            // It bounces twice.
            1 => {
                let gap = 0.045 + 0.05 * luck;
                let again = gap * (1.7 + 0.3 * other);
                let blows =
                    blow(t, 0.0, 0.018) + 0.6 * blow(t, gap, 0.015) + 0.35 * blow(t, again, 0.012);
                2.2 * self.air(480.0, 0.7, blows).1 + 0.7 * self.tone(105.0) * blow(t, 0.0, 0.06)
            }
            // Rubber, low and soft.
            2 => {
                let body = self.tone(62.0 + 30.0 * (-25.0 * t).exp());
                let body = body * blow(t, 0.0, 0.11 + 0.05 * luck);
                1.1 * body + self.air(240.0, 1.0, 1.0).0 * blow(t, 0.0, 0.05)
            }
            // Two shells that rub.
            3 => {
                let grip = 0.7 + 0.3 * (t * (60.0 + 40.0 * other) * TAU).sin();
                let rub = self.air(650.0 - 900.0 * t, 0.6, 1.0).1;
                let rub = rub * blow(t, 0.015, 0.05 + 0.05 * luck) * grip;
                1.5 * rub + self.tone(110.0) * blow(t, 0.0, 0.035)
            }
            // A plain knock.
            _ => {
                let body = self.tone(95.0 + 85.0 * (-45.0 * t).exp()) * blow(t, 0.0, 0.077);
                0.9 * body + 1.4 * self.air(700.0, 0.8, 1.0).0 * blow(t, 0.0, 0.018)
            }
        }
    }

    fn landing(&mut self, t: f32) -> f32 {
        let luck = self.luck[0];
        match self.recipe {
            // The front wheels, then the back ones.
            0 => {
                let gap = 0.045 + 0.04 * luck;
                let blows = 0.7 * blow(t, 0.0, 0.03) + blow(t, gap, 0.04);
                2.4 * self.air(210.0, 0.6, blows).1 + 0.5 * self.tone(74.0) * blow(t, gap, 0.06)
            }
            // The springs give.
            1 => {
                let spring = (t * (9.0 + 4.0 * luck) * TAU).sin() * (-6.0 * t).exp();
                let body = self.tone(78.0 * (1.0 + 0.12 * spring)) * blow(t, 0.0, 0.10);
                0.7 * body + self.air(420.0, 0.9, 1.0).0 * blow(t, 0.0, 0.03)
            }
            _ => {
                let body = self.tone(70.0 + 50.0 * (-40.0 * t).exp()) * blow(t, 0.0, 0.062);
                0.6 * body + 0.8 * self.air(350.0, 1.0, 1.0).0 * blow(t, 0.0, 0.045)
            }
        }
    }

    fn fall(&mut self, t: f32) -> f32 {
        let end = (1.0 - t / FALL).max(0.0).powf(1.4);
        match self.recipe {
            // Surprised first, then down.
            0 => {
                let up = 170.0 * (9.0 * t).min(1.5).sin();
                let hertz = 300.0 + up - 260.0 * (t - 0.2).max(0.0);
                0.4 * self.tone(hertz) * (t / 0.03).min(1.0) * end
            }
            // Only the wind.
            1 => {
                let gust = 1.0 + 0.12 * (5.0 * t * TAU).sin();
                let hertz = (900.0 * (-1.4 * t).exp() + 120.0) * gust;
                1.8 * self.air(hertz, 0.3, 1.0).1 * (t / 0.12).min(1.0) * end
            }
            _ => {
                let shake = 1.0 + 0.02 * (6.5 * t * TAU).sin();
                let voice = self.tone(420.0 * (-1.5 * t).exp() * shake);
                let air = self.air(500.0 * (-t).exp(), 0.8, 1.0).0;
                (0.45 * voice + 0.35 * air) * (t / 0.05).min(1.0) * end
            }
        }
    }

    fn back(&mut self, t: f32) -> f32 {
        let notes: &[(f32, f32)] = match self.recipe {
            0 => &[(0.0, 196.0), (0.08, 247.0), (0.16, 294.0)],
            _ => &[(0.0, 196.0), (0.11, 294.0)],
        };
        let (from, hertz) = notes
            .iter()
            .copied()
            .rfind(|(from, _)| *from <= t)
            .unwrap_or((0.0, 196.0));
        0.45 * self.tone(hertz) * (-(t - from) * 9.0).exp() * (120.0 * t).min(1.0)
    }

    /// Wood and cardboard: a short noise that two hollows colour, and a body under it.
    fn touch(&mut self, t: f32, touch: Touch) -> f32 {
        // The hollows in hertz, how long each part lasts, and how loud the body is.
        let (hollows, strike, body, below) = match touch {
            Touch::Move => ([1150.0, 2300.0], 0.004, (310.0, 0.008), 0.25),
            Touch::Press => ([520.0, 1300.0], 0.011, (150.0, 0.022), 0.6),
            Touch::Back => ([370.0, 920.0], 0.012, (105.0, 0.024), 0.6),
            Touch::Start => ([330.0, 780.0], 0.017, (88.0, 0.040), 1.0),
            Touch::Refused => ([170.0, 260.0], 0.012, (74.0, 0.018), 0.5),
        };
        let [luck, other] = self.luck;
        let x = self.dice.noise() * blow(t, 0.0, strike);
        self.first
            .tune(hollows[0] * (0.94 + 0.12 * luck) * self.pitch, 0.22);
        self.second
            .tune(hollows[1] * (0.94 + 0.12 * other) * self.pitch, 0.3);
        let struck = 2.0 * self.first.band(x) + 0.9 * self.second.band(x);
        let (hertz, seconds) = body;
        let sinking = 1.0 + 0.5 * (-90.0 * t).exp();
        struck + below * self.tone(hertz * sinking) * blow(t, 0.0, seconds)
    }

    /// A bar of wood, struck with something soft.
    fn bar(&mut self, t: f32, hertz: f32, seconds: f32) -> f32 {
        let note = self.tone(hertz) * blow(t, 0.0, seconds);
        let strike = (4.0 * self.phase * TAU).sin() * blow(t, 0.0, 0.021);
        0.6 * note + 0.15 * strike
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RATE;

    const ALL: [Effect; 24] = [
        Effect::Boost(1.0),
        Effect::Hit(1.0),
        Effect::Landing,
        Effect::Fall,
        Effect::Return,
        Effect::Count,
        Effect::Go,
        Effect::Lap,
        Effect::LastLap,
        Effect::Finish(Finish::First),
        Effect::Finish(Finish::Podium),
        Effect::Finish(Finish::Middle),
        Effect::Finish(Finish::Last),
        Effect::Menu(Touch::Move),
        Effect::Menu(Touch::Press),
        Effect::Menu(Touch::Back),
        Effect::Menu(Touch::Start),
        Effect::Menu(Touch::Refused),
        Effect::Trick(Trick::Opened),
        Effect::Trick(Trick::Drawn),
        Effect::Trick(Trick::Thrown),
        Effect::Trick(Trick::Blown),
        Effect::Trick(Trick::Popped),
        Effect::Trick(Trick::SpunOut),
    ];

    #[test]
    fn effects_do_not_share_their_last_recipe() {
        let kinds = ALL.map(Effect::kind);
        assert_eq!(kinds, std::array::from_fn(|n| n));
        assert_eq!(kinds.len(), Effect::KINDS);
    }

    fn sound(mut voice: Voice) -> Vec<f32> {
        let mut sound = Vec::new();
        while !voice.is_over() {
            sound.push(voice.next());
            assert!(sound.len() < 3 * RATE as usize, "it never ends");
        }
        sound
    }

    #[test]
    fn every_recipe_is_heard_and_ends_without_a_click() {
        let hear = |effect: Effect| {
            let mut deck = Deck::new(1);
            let mut heard = vec![0; effect.recipes()];
            for _ in 0..40 {
                let voice = deck.play(effect, 0.0);
                heard[voice.recipe] += 1;
                if heard[voice.recipe] > 3 {
                    continue;
                }
                let name = format!("{effect:?}, recipe {}", voice.recipe);
                let sound = sound(voice);
                let peak = sound.iter().fold(0.0_f32, |most, x| most.max(x.abs()));
                assert!((0.1..1.6).contains(&peak), "{name}: {peak}");
                let [first, .., last] = sound[..] else {
                    panic!("{name} is empty");
                };
                assert!(first.abs() < 0.02 && last.abs() < 0.02, "{name}: {last}");
            }
            assert!(!heard.contains(&0), "{effect:?}: {heard:?}");
        };
        std::thread::scope(|scope| {
            for effect in ALL {
                scope.spawn(move || hear(effect));
            }
        });
    }

    #[test]
    fn no_recipe_comes_twice_in_a_row() {
        let mut deck = Deck::new(4);
        let drawn: Vec<_> = (0..200)
            .map(|_| deck.play(Effect::Hit(0.5), 0.0).recipe)
            .collect();
        assert!(drawn.windows(2).all(|two| two[0] != two[1]));
    }

    #[test]
    fn what_players_learn_never_changes() {
        let mut deck = Deck::new(4);
        for effect in &ALL[5..13] {
            let effect = *effect;
            let first = sound(deck.play(effect, 0.0));
            assert_eq!(first, sound(deck.play(effect, 0.0)));
        }
    }

    #[test]
    fn the_menu_answers_shortly_and_never_twice_alike() {
        let mut deck = Deck::new(4);
        for effect in &ALL[13..18] {
            let [first, second] = [(); 2].map(|()| sound(deck.play(*effect, 0.0)));
            assert!(first.len() < RATE as usize * 15 / 100, "{effect:?}");
            assert_ne!(first, second, "{effect:?}");
            let energy = |part: &[f32]| part.iter().map(|x| x * x).sum::<f32>();
            let (start, end) = first.split_at(first.len() / 2);
            assert!(energy(end) < energy(start) / 20.0, "{effect:?} is held");
        }
    }

    #[test]
    fn an_effect_can_wait() {
        let mut voice = Deck::new(1).play(Effect::Go, 0.1);
        let silent = (0..RATE / 10 - 5).all(|_| voice.next() == 0.0);
        assert!(silent && !voice.is_over());
        assert!((0..1000).any(|_| voice.next().abs() > 0.1));
    }
}
