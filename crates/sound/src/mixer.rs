use std::f32::consts::{FRAC_PI_4, SQRT_2};

use glam::Vec3;

use crate::ears::Ears;
use crate::effect::{Deck, Effect, Voice};
use crate::engine::{Answer, Engine, Motor, Work};
use crate::limiter::Limiter;
use crate::rays::Acoustics;
use crate::room::Room;
use crate::signal::{Around, Filter, Traits, pace};
use crate::taste::{Layer, Taste};
use crate::wheels::{Terrain, Wheels};
use crate::{BLOCK, BLOCK_PERIOD, Frame};

/// The most karts in a race.
pub const KARTS: usize = 10;
/// Effects heard at once. One more would add noise and no sense.
const VOICES: usize = 12;
/// Without news for this long, the race is paused or lost, and its engines stop.
const PATIENCE: f32 = 0.3;

const ENGINE: f32 = 0.34;
/// How loud all the karts without a view are together, next to one that has one.
const CROWD: f32 = 0.4;
const WHEELS: f32 = 0.42;
const EFFECT: f32 = 0.5;
const COUNTDOWN: f32 = 0.3;

/// A kart on the grid.
#[derive(Clone, Copy, Debug)]
pub struct Starter {
    pub engine: &'static Engine,
    pub answer: Answer,
}

/// What a race sounds like now.
#[derive(Clone, Debug)]
pub struct Scene {
    /// Players in front of this screen.
    pub views: usize,
    pub karts: [Option<Kart>; KARTS],
    /// What has just happened.
    pub cues: Vec<Cue>,
    /// From 0 to 1.
    pub volume: f32,
    /// How much gets through what stands before all of it, from 0, a wall, to 1, nothing.
    pub through: f32,
    pub taste: Taste,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kart {
    /// 1 at the top speed on the road.
    pub speed: f32,
    /// How hard the engine pushes, from 0 to 1.
    pub load: f32,
    pub hum: Hum,
    pub on: &'static Terrain,
    pub place: Place,
    pub whose: Whose,
    /// The player on this screen who hears it best, counted from the first view.
    pub view: usize,
}

/// Who drives a kart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Whose {
    /// Someone in front of this screen.
    Player,
    /// Anyone else, heard this loud, from 0 to 1.
    Other(f32),
}

impl Whose {
    fn level(self) -> f32 {
        match self {
            Self::Player => 1.0,
            Self::Other(level) => level,
        }
    }

    fn engine(self) -> Layer {
        match self {
            Self::Player => Layer::OwnEngine,
            Self::Other(_) => Layer::OtherEngines,
        }
    }
}

/// What the wheels do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hum {
    Rolling,
    Airborne,
    Drifting,
    /// The drift has earned the small boost.
    Charged,
    /// The drift has earned the large one.
    FullyCharged,
}

/// Where a kart is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// On the side of its view on the screen, from -1, the left, to 1.
    Screen(f32),
    /// Around the only player: metres to the right, up and ahead. Zero is their own kart.
    Around(Vec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    /// None for what everyone hears alike.
    pub kart: Option<usize>,
    pub effect: Effect,
}

struct Player {
    motor: Motor,
    wheels: Wheels,
    ears: Ears,
    /// By how much its effects come late, so that ten boosts do not make one.
    late: f32,
    gains: Frame,
    wall: Wall,
}

/// Keeps the high sounds first.
struct Wall {
    through: f32,
    filter: Filter,
}

impl Wall {
    fn new(through: f32) -> Self {
        Self {
            through,
            filter: Filter::default(),
        }
    }

    fn muffle<'a>(&mut self, sound: impl Iterator<Item = &'a mut f32>, through: f32) {
        self.through += (through - self.through) * pace(0.12);
        self.filter.tune(300.0 * 60.0_f32.powf(self.through), 1.4);
        if self.through < 0.999 {
            let level = 0.12 + 0.88 * self.through;
            sound.for_each(|x| *x = self.filter.low(*x) * level);
        }
    }
}

/// Mixes one race.
pub struct Mixer {
    players: Vec<Player>,
    scene: Option<Scene>,
    deck: Deck,
    voices: Vec<(Option<usize>, Voice)>,
    /// Before each ear.
    walls: [Wall; 2],
    limiter: Limiter,
    acoustics: Acoustics,
    rooms: Vec<Room>,
    taste: Taste,
    silence: f32,
    master: f32,
}

impl Mixer {
    pub fn new(starters: &[Starter]) -> Self {
        let players = starters.iter().take(KARTS).enumerate();
        let players = players.map(|(kart, starter)| Player {
            motor: Motor::new(starter.engine, starter.answer, kart),
            wheels: Wheels::new(kart),
            ears: Ears::new(),
            late: match starter.answer {
                Answer::Exact => 0.0,
                Answer::Loose => Traits::of(kart).draw(Around::new(0.07, 1.0)),
            },
            gains: [0.0; 2],
            wall: Wall::new(1.0),
        });
        Self {
            players: players.collect(),
            scene: None,
            deck: Deck::new(7),
            voices: Vec::with_capacity(VOICES),
            walls: [1.0; 2].map(Wall::new),
            limiter: Limiter::new(),
            acoustics: Acoustics::OPEN,
            rooms: (0..KARTS).map(|_| Room::new()).collect(),
            taste: Taste::NEUTRAL,
            silence: 0.0,
            master: 0.0,
        }
    }

    pub fn hear(&mut self, scene: Scene) {
        for cue in &scene.cues {
            if self.voices.len() < VOICES {
                let late = cue.kart.and_then(|kart| self.players.get(kart));
                let voice = self.deck.play(cue.effect, late.map_or(0.0, |p| p.late));
                self.voices.push((cue.kart, voice));
            }
        }
        if self.scene.is_none() {
            self.walls = [scene.through; 2].map(Wall::new);
        }
        self.scene = Some(scene);
        self.silence = 0.0;
    }

    /// What the rays have found, until they find something else.
    pub fn surround(&mut self, acoustics: Acoustics) {
        self.acoustics = acoustics;
    }

    /// Without news, what is heard fades out.
    pub fn is_silent(&self) -> bool {
        self.master < 1e-3
    }

    /// The race is over for this screen.
    pub fn stop(&mut self) {
        self.scene = self.scene.take().map(|scene| Scene {
            volume: 0.0,
            ..scene
        });
    }

    pub fn play(&mut self) -> [Frame; BLOCK] {
        self.silence += BLOCK_PERIOD;
        let mut mix = [[0.0; 2]; BLOCK];
        let volume = match &self.scene {
            Some(scene) if self.silence < PATIENCE => scene.volume.clamp(0.0, 1.0),
            _ => 0.0,
        };
        let before = self.master;
        self.master += (volume - before) * pace(0.05);
        let Some(scene) = &self.scene else {
            return mix;
        };
        if volume <= 0.0 && self.master < 1e-3 {
            self.voices.clear();
            return mix;
        }

        self.taste.follow(&scene.taste);
        let views = scene.views.max(1) as f32;
        // Together, the engines take little more room than one, and what happens is heard above.
        let engines = ENGINE * views.powf(-0.6);
        let effects = EFFECT * views.powf(-0.3);
        let crowd = engines * crowd(&scene.karts);
        let echoes = self.taste[Layer::Echoes];
        let mut sent = [[0.0; BLOCK]; KARTS];
        for (kart, (player, now)) in self.players.iter_mut().zip(&scene.karts).enumerate() {
            let Some(now) = now else { continue };
            let level = match now.whose {
                Whose::Player => engines,
                Whose::Other(_) => crowd,
            };
            let mut sound = player.play(now, level, &self.taste);
            let own = self.voices.iter_mut().filter(|(of, _)| *of == Some(kart));
            for (_, voice) in own {
                let level = effects * self.taste[voice.layer()];
                sound.iter_mut().for_each(|x| *x += voice.next() * level);
            }
            let through = 1.0 - (1.0 - self.acoustics.through[kart]) * echoes.min(1.0);
            player.wall.muffle(sound.iter_mut(), through);
            player.place(now, &sound, &mut mix);
            if let Some(sent) = sent.get_mut(now.view) {
                let level = now.whose.level();
                sent.iter_mut()
                    .zip(sound)
                    .for_each(|(sum, x)| *sum += x * level);
            }
        }
        let rooms = self.rooms.iter_mut().zip(&self.acoustics.views).zip(&sent);
        for (view, ((room, around), sent)) in rooms.enumerate().take(scene.views) {
            let heard = |kart: &&Kart| kart.view == view;
            let Some(own) = scene.karts.iter().flatten().find(heard) else {
                continue;
            };
            for (frame, back) in mix.iter_mut().zip(room.play(sent, around)) {
                let back = match own.place {
                    Place::Around(_) => back,
                    // On one pair of speakers, a view keeps its echo on its own side.
                    Place::Screen(side) => pan(side).map(|gain| gain * (back[0] + back[1]) / 2.0),
                };
                frame
                    .iter_mut()
                    .zip(back)
                    .for_each(|(x, back)| *x += back * echoes);
            }
        }
        for (_, voice) in self.voices.iter_mut().filter(|(of, _)| of.is_none()) {
            let level = COUNTDOWN * self.taste[voice.layer()];
            for frame in &mut mix {
                let x = voice.next() * level;
                *frame = frame.map(|ear| ear + x);
            }
        }
        self.voices.retain(|(_, voice)| !voice.is_over());

        for (ear, wall) in self.walls.iter_mut().enumerate() {
            wall.muffle(mix.iter_mut().map(|frame| &mut frame[ear]), scene.through);
        }
        let mut mix = self.limiter.play(mix);
        for (n, frame) in mix.iter_mut().enumerate() {
            let gain = before + (self.master - before) * n as f32 / BLOCK as f32;
            *frame = frame.map(|x| x * gain);
        }
        mix
    }
}

/// What turns the others down when there are many, so that players hear their own engine.
fn crowd(karts: &[Option<Kart>]) -> f32 {
    let others = karts.iter().flatten().filter_map(|kart| match kart.whose {
        Whose::Player => None,
        Whose::Other(level) => Some(level * level),
    });
    CROWD / others.sum::<f32>().sqrt().max(CROWD)
}

/// How loud each speaker is for a side of the screen.
fn pan(side: f32) -> Frame {
    let angle = (0.6 * side.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    [angle.cos(), angle.sin()].map(|share| share * SQRT_2)
}

impl Player {
    fn play(&mut self, now: &Kart, level: f32, taste: &Taste) -> [f32; BLOCK] {
        let (slip, drift) = match now.hum {
            Hum::Rolling => (0.0, None),
            Hum::Airborne => (1.0, None),
            Hum::Drifting => (0.6, Some(0.0)),
            Hum::Charged => (0.6, Some(0.5)),
            Hum::FullyCharged => (0.6, Some(1.0)),
        };
        let speed = match now.hum {
            Hum::Airborne => 0.0,
            _ => now.speed,
        };
        let (mut engine, mut wheels) = ([0.0; BLOCK], [0.0; BLOCK]);
        let work = Work {
            speed: now.speed,
            load: now.load,
            slip,
        };
        self.motor.play(work, taste, &mut engine);
        self.wheels.play(now.on, speed, drift, taste, &mut wheels);
        let own = taste[now.whose.engine()];
        std::array::from_fn(|n| (own * engine[n] + WHEELS / ENGINE * wheels[n]) * level)
    }

    fn place(&mut self, now: &Kart, sound: &[f32; BLOCK], mix: &mut [Frame; BLOCK]) {
        let goal = match now.place {
            Place::Screen(side) => pan(side).map(|share| share * now.whose.level()),
            Place::Around(_) => [now.whose.level(); 2],
        };
        let before = self.gains;
        for (gain, goal) in self.gains.iter_mut().zip(goal) {
            *gain += (goal - *gain) * pace(0.05);
        }
        let after = self.gains;
        let mut add = |n: usize, frame: Frame| {
            let part = n as f32 / BLOCK as f32;
            for ear in [0, 1] {
                mix[n][ear] += frame[ear] * (before[ear] + (after[ear] - before[ear]) * part);
            }
        };
        match now.place {
            Place::Screen(_) => {
                for (n, x) in sound.iter().enumerate() {
                    add(n, [*x; 2]);
                }
            }
            Place::Around(from) => self.ears.play(sound, from, add),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{SINGLE, TWIN};
    use crate::limiter::CEILING;
    use crate::wheels::{GRAVEL, ROAD};

    fn kart(speed: f32, place: Place) -> Kart {
        Kart {
            speed,
            load: 0.8,
            hum: Hum::Rolling,
            on: &ROAD,
            place,
            whose: Whose::Player,
            view: 0,
        }
    }

    fn scene(karts: &[Kart]) -> Scene {
        Scene {
            views: karts.len(),
            karts: std::array::from_fn(|n| karts.get(n).copied()),
            cues: Vec::new(),
            volume: 1.0,
            through: 1.0,
            taste: Taste::NEUTRAL,
        }
    }

    fn mixer(karts: usize) -> Mixer {
        let starters: Vec<_> = (0..karts)
            .map(|kart| Starter {
                engine: if kart % 2 == 0 { &TWIN } else { &SINGLE },
                answer: Answer::Loose,
            })
            .collect();
        Mixer::new(&starters)
    }

    /// Hears the scene again every few blocks, as the game does.
    fn play(mixer: &mut Mixer, scene: &Scene, seconds: f32) -> Vec<Frame> {
        let mut frames = Vec::new();
        for block in 0..(seconds / BLOCK_PERIOD) as usize {
            if block % 25 == 0 {
                mixer.hear(scene.clone());
            }
            frames.extend(mixer.play());
        }
        frames
    }

    fn level(frames: &[Frame], ear: usize) -> f32 {
        let sum: f32 = frames.iter().map(|frame| frame[ear] * frame[ear]).sum();
        (sum / frames.len() as f32).sqrt()
    }

    #[test]
    fn the_loudest_race_stays_under_the_ceiling() {
        let karts: Vec<_> = (0..KARTS)
            .map(|n| Kart {
                hum: Hum::FullyCharged,
                ..kart(1.3, Place::Screen(n as f32 / 5.0 - 1.0))
            })
            .collect();
        let mut scene = scene(&karts);
        scene.views = 1;
        scene.cues = (0..KARTS)
            .map(|n| Cue {
                kart: Some(n),
                effect: Effect::Hit(1.0),
            })
            .collect();
        let mut mixer = mixer(KARTS);
        let frames = play(&mut mixer, &scene, 5.0);
        assert!(mixer.voices.len() <= VOICES);
        let peak = frames.iter().flatten().fold(0.0_f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.9 * CEILING && peak <= CEILING, "{peak}");
    }

    #[test]
    fn ten_engines_are_no_louder_than_one() {
        let of = |karts: usize| {
            let scene = scene(&vec![kart(0.9, Place::Screen(0.0)); karts]);
            level(&play(&mut mixer(karts), &scene, 6.0)[48_000..], 0)
        };
        let (one, ten) = (of(1), of(10));
        assert!((0.4..1.2).contains(&(ten / one)), "{one} {ten}");
    }

    #[test]
    fn a_crowd_is_turned_down_and_one_rival_far_away_is_not() {
        let at = |whose| {
            Some(Kart {
                whose,
                ..kart(0.9, Place::Screen(0.0))
            })
        };
        let (own, near) = (at(Whose::Player), at(Whose::Other(0.8)));
        assert_eq!(crowd(&[own, None, at(Whose::Other(0.3))]), 1.0);
        assert!((crowd(&[own, near]) - 0.5).abs() < 1e-6);
        assert!((crowd(&[near, own, near, near, near]) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn players_hear_their_own_engine_over_all_the_others() {
        let of = |own: Layer| {
            let mut karts = [kart(0.95, Place::Screen(0.0)); KARTS];
            for other in &mut karts[1..] {
                other.whose = Whose::Other(0.8);
            }
            let mut scene = scene(&karts);
            scene.views = 1;
            scene.taste = Taste::new(|layer| match layer {
                Layer::Tone | Layer::Life => 1.0,
                layer if layer == own => 1.0,
                _ => 0.0,
            });
            level(&play(&mut mixer(KARTS), &scene, 6.0)[48_000..], 0)
        };
        let (own, others) = (of(Layer::OwnEngine), of(Layer::OtherEngines));
        assert!(own > 1.6 * others, "{own} {others}");
    }

    #[test]
    fn a_kart_is_heard_on_its_side() {
        for (left, right) in [
            (Place::Screen(-1.0), Place::Screen(1.0)),
            (Place::Around(Vec3::NEG_X), Place::Around(Vec3::X)),
        ] {
            let frames = play(&mut mixer(1), &scene(&[kart(0.8, left)]), 2.0);
            assert!(level(&frames, 0) > 1.5 * level(&frames, 1), "{left:?}");
            let frames = play(&mut mixer(1), &scene(&[kart(0.8, right)]), 2.0);
            assert!(level(&frames, 1) > 1.5 * level(&frames, 0), "{right:?}");
        }
    }

    #[test]
    fn a_race_without_news_falls_silent_then_comes_back() {
        let scene = scene(&[kart(0.8, Place::Screen(0.0))]);
        let mut mixer = mixer(1);
        assert!(mixer.is_silent());
        play(&mut mixer, &scene, 1.0);
        assert!(!mixer.is_silent());
        let blocks = |seconds: f32| 0..(seconds / BLOCK_PERIOD) as usize;
        blocks(0.25).for_each(|_| _ = mixer.play());
        assert!(!mixer.is_silent(), "a slow frame is not a pause");
        blocks(0.6).for_each(|_| _ = mixer.play());
        assert!(mixer.is_silent());
        assert_eq!(mixer.play(), [[0.0; 2]; BLOCK]);
        play(&mut mixer, &scene, 0.5);
        assert!(!mixer.is_silent());
    }

    #[test]
    fn a_race_that_stops_fades_at_once() {
        let mut mixer = mixer(1);
        play(&mut mixer, &scene(&[kart(0.8, Place::Screen(0.0))]), 1.0);
        mixer.stop();
        let next = mixer.play();
        assert!(level(&next, 0) > 0.0, "no click");
        (0..(0.4 / BLOCK_PERIOD) as usize).for_each(|_| _ = mixer.play());
        assert!(mixer.is_silent());
    }

    #[test]
    fn the_volume_goes_down_to_nothing() {
        let mut scene = scene(&[kart(0.8, Place::Screen(0.0))]);
        let of = |scene: &Scene| level(&play(&mut mixer(1), scene, 2.0)[48_000..], 0);
        let full = of(&scene);
        scene.volume = 0.5;
        assert!((of(&scene) / full - 0.5).abs() < 0.02);
        scene.volume = 0.0;
        assert_eq!(of(&scene), 0.0);
    }

    #[test]
    fn effects_are_heard_over_an_engine() {
        let mut scene = scene(&[kart(0.0, Place::Screen(0.0))]);
        let quiet = level(&play(&mut mixer(1), &scene, 0.6), 0);
        for (kart, effect) in [(None, Effect::Go), (Some(0), Effect::Hit(1.0))] {
            let mut mixer = mixer(1);
            play(&mut mixer, &scene, 0.3);
            scene.cues = vec![Cue { kart, effect }];
            mixer.hear(scene.clone());
            scene.cues.clear();
            let loud = level(&play(&mut mixer, &scene, 0.3), 0);
            assert!(loud > 1.5 * quiet, "{effect:?}: {loud} {quiet}");
        }
    }

    #[test]
    fn a_wall_muffles_a_rival_and_the_slider_removes_it() {
        let rival = Kart {
            whose: Whose::Other(0.8),
            ..kart(0.9, Place::Screen(0.0))
        };
        let of = |through: f32, echoes: f32| {
            let mut mixer = mixer(1);
            let mut acoustics = Acoustics::OPEN;
            acoustics.through[0] = through;
            mixer.surround(acoustics);
            let mut scene = scene(&[rival]);
            scene.taste = Taste::new(|layer| if layer == Layer::Echoes { echoes } else { 1.0 });
            let frames = play(&mut mixer, &scene, 2.5).split_off(48_000);
            let steps: Vec<_> = frames
                .windows(2)
                .map(|two| [two[1][0] - two[0][0]; 2])
                .collect();
            (level(&frames, 0), level(&steps, 0))
        };
        let (open, half, hidden) = (of(1.0, 1.0), of(0.5, 1.0), of(0.0, 1.0));
        let shares = [half.0, hidden.0].map(|level| level / open.0);
        assert!((shares[0] - 0.56).abs() < 0.01, "{shares:?}");
        assert!((shares[1] - 0.112).abs() < 0.003, "{shares:?}");
        assert!(hidden.1 / hidden.0 < 0.7 * open.1 / open.0, "duller");
        assert_eq!(of(0.0, 0.0), open);
        assert_eq!(of(0.0, 1.5), hidden);
    }

    #[test]
    fn a_whole_race_is_heard_through_a_wall() {
        let hidden = Scene {
            through: 0.0,
            ..scene(&[kart(0.9, Place::Screen(0.0))])
        };
        let mut open = hidden.clone();
        open.through = 1.0;
        let (mut behind, mut before) = (mixer(1), mixer(1));
        let share = |behind: &mut Mixer, before: &mut Mixer, seconds| {
            let hidden = play(behind, &hidden, seconds);
            level(&hidden, 0) / level(&play(before, &open, seconds), 0)
        };
        let first = share(&mut behind, &mut before, 0.1);
        assert!(first < 0.13, "it starts behind the wall: {first}");
        let later = share(&mut behind, &mut before, 1.0);
        assert!((0.05..0.13).contains(&later), "{later}");
        let opened = play(&mut behind, &open, 1.0).split_off(38_400);
        let share = level(&opened, 1) / level(&play(&mut before, &open, 1.0), 1);
        assert!((share - 1.0).abs() < 0.1, "{share}");
    }

    #[test]
    fn each_view_keeps_its_echo_on_its_side() {
        let views = [-1.0, 1.0].map(|side| kart(0.8, Place::Screen(side)));
        let views = [
            views[0],
            Kart {
                view: 1,
                ..views[1]
            },
        ];
        let echo = |view: usize, echoes: f32| {
            let mut scene = scene(&views);
            scene.taste = Taste::new(|layer| if layer == Layer::Echoes { echoes } else { 1.0 });
            let mut acoustics = Acoustics::OPEN;
            acoustics.views[view].closed = 0.9;
            let (mut with, mut without) = (mixer(2), mixer(2));
            with.surround(acoustics);
            let with = play(&mut with, &scene, 2.0);
            let pairs = with.into_iter().zip(play(&mut without, &scene, 2.0));
            // Once the taste has settled.
            let pairs = pairs.skip(48_000);
            let gaps: Vec<_> = pairs.map(|(a, b)| [a[0] - b[0], a[1] - b[1]]).collect();
            [level(&gaps, 0), level(&gaps, 1)]
        };
        let ([l, r], [far_l, far_r]) = (echo(0, 1.0), echo(1, 1.0));
        assert!((l / 0.0116 - 1.0).abs() < 0.03 && l > 1.5 * r, "{l} {r}");
        assert!(far_r > 1.5 * far_l, "{far_l} {far_r}");
        assert!(echo(0, 0.0)[0] < 1e-9);
        assert!((echo(0, 0.5)[0] / l - 0.5).abs() < 0.05);
    }

    #[test]
    fn a_rival_echoes_as_loud_as_they_are_heard() {
        let echo = |level: f32| {
            let scene = scene(&[Kart {
                whose: Whose::Other(level),
                ..kart(0.8, Place::Around(Vec3::ZERO))
            }]);
            let mut acoustics = Acoustics::OPEN;
            acoustics.views[0].closed = 0.9;
            let (mut with, mut without) = (mixer(1), mixer(1));
            with.surround(acoustics);
            let with = play(&mut with, &scene, 1.5);
            let pairs = with.into_iter().zip(play(&mut without, &scene, 1.5));
            let gaps: Vec<_> = pairs.map(|(a, b)| [a[0] - b[0]; 2]).collect();
            self::level(&gaps[24_000..], 0)
        };
        assert!((echo(0.1) / echo(0.4) - 0.25).abs() < 0.01);
    }

    #[test]
    fn the_only_player_hears_the_echo_in_the_ear_of_the_wall() {
        let scene = scene(&[kart(0.8, Place::Around(Vec3::ZERO))]);
        let mut acoustics = Acoustics::OPEN;
        acoustics.views[0].echoes[1].level = 0.8;
        let mut mixer = mixer(1);
        mixer.surround(acoustics);
        let frames = play(&mut mixer, &scene, 3.0).split_off(48_000);
        assert!(level(&frames, 1) > 1.05 * level(&frames, 0));
    }

    fn player() -> Player {
        mixer(1).players.remove(0)
    }

    #[test]
    fn a_kart_crosses_the_screen_without_a_click() {
        let mut player = player();
        let mut heard = |side: f32, seconds: f32| {
            let mut frames = Vec::new();
            for _ in 0..(seconds / BLOCK_PERIOD) as usize {
                let mut mix = [[1.0; 2]; BLOCK];
                let kart = Kart {
                    whose: Whose::Other(0.5),
                    ..kart(0.8, Place::Screen(side))
                };
                player.place(&kart, &[1.0; BLOCK], &mut mix);
                frames.extend(mix.map(|frame| frame.map(|x| x - 1.0)));
            }
            frames
        };
        let left = heard(-1.0, 0.5);
        let [l, r] = left[left.len() - 1];
        assert!(l > 2.5 * r && r > 0.1, "{l} {r}");
        assert!((l * l + r * r - 0.5).abs() < 0.01, "as loud on each side");
        let crossing = heard(1.0, 0.5);
        let [first, last] = [crossing[0], crossing[crossing.len() - 1]];
        assert!((last[1] - l).abs() < 0.01 && (last[0] - r).abs() < 0.01);
        assert!((first[0] - l).abs() < 0.01);
        let steps = crossing.windows(2).map(|two| two[1][1] - two[0][1]);
        assert!(steps.clone().all(|step| (-1e-6..0.001).contains(&step)));
        let half = crossing.iter().position(|f| f[1] > (l + r) / 2.0);
        assert!((1000..3000).contains(&half.unwrap()), "{half:?}");
    }

    #[test]
    fn a_drift_is_heard_over_the_engine_and_more_when_charged() {
        let of = |hum| {
            let mut player = player();
            let kart = Kart {
                hum,
                ..kart(0.8, Place::Screen(0.0))
            };
            let blocks = 0..(3.0 / BLOCK_PERIOD) as usize;
            let sound = blocks.flat_map(|_| player.play(&kart, 1.0, &Taste::NEUTRAL));
            level(&sound.map(|x| [x; 2]).collect::<Vec<_>>(), 0)
        };
        let heard = [Hum::Rolling, Hum::Drifting, Hum::Charged, Hum::FullyCharged].map(of);
        assert!(
            heard.windows(2).all(|two| two[1] > 1.04 * two[0]),
            "{heard:?}"
        );
    }

    #[test]
    fn wheels_are_heard_under_the_engine_and_not_in_the_air() {
        let of = |hum| {
            let mut player = player();
            let kart = Kart {
                hum,
                ..kart(0.8, Place::Screen(0.0))
            };
            let (mut motor, mut both) = (self::player().motor, Vec::new());
            let mut wheels = Vec::new();
            let slip = if hum == Hum::Airborne { 1.0 } else { 0.0 };
            for _ in 0..(1.0 / BLOCK_PERIOD) as usize {
                let mut engine = [0.0; BLOCK];
                let work = Work {
                    speed: 0.8,
                    load: 0.8,
                    slip,
                };
                motor.play(work, &Taste::NEUTRAL, &mut engine);
                let sound = player.play(&kart, 1.0, &Taste::NEUTRAL);
                wheels.extend(sound.iter().zip(engine).map(|(a, b)| [a - b; 2]));
                both.extend(engine.map(|x| [x; 2]));
            }
            level(&wheels[24_000..], 0) / level(&both[24_000..], 0)
        };
        let (rolling, flying) = (of(Hum::Rolling), of(Hum::Airborne));
        assert!((0.05..0.6).contains(&rolling), "{rolling}");
        assert!(flying < 0.1 * rolling, "{flying}");
    }

    /// What a cue adds to a scene.
    fn added(views: usize, cue: Cue) -> f32 {
        let mut scene = scene(&[kart(0.0, Place::Screen(0.0))]);
        scene.views = views;
        let (mut with, mut without) = (mixer(1), mixer(1));
        let mut run = |cues: Vec<Cue>, seconds| {
            without.hear(scene.clone());
            let without = play(&mut without, &scene, seconds);
            with.hear(Scene {
                cues,
                ..scene.clone()
            });
            let with = play(&mut with, &scene, seconds);
            let gaps = with.iter().zip(without).map(|(a, b)| [a[0] - b[0]; 2]);
            level(&gaps.collect::<Vec<_>>(), 0)
        };
        run(Vec::new(), 0.3);
        run(vec![cue], 0.3)
    }

    #[test]
    fn effects_make_room_for_other_views_and_the_countdown_does_not() {
        let hit = |views| {
            let effect = Effect::Hit(0.3);
            added(
                views,
                Cue {
                    kart: Some(0),
                    effect,
                },
            )
        };
        let count = |views| {
            added(
                views,
                Cue {
                    kart: None,
                    effect: Effect::Count,
                },
            )
        };
        assert!((hit(10) / hit(1) - 0.5).abs() < 0.02);
        assert!((count(10) / count(1) - 1.0).abs() < 0.02);
        assert!((0.06..0.075).contains(&count(1)));
        assert!((0.02..0.1).contains(&hit(1)));
    }

    #[test]
    fn a_race_that_stops_goes_down_without_a_step() {
        let scene = scene(&[kart(0.8, Place::Screen(0.0))]);
        let (mut stopped, mut other) = (mixer(1), mixer(1));
        play(&mut stopped, &scene, 1.0);
        play(&mut other, &scene, 1.0);
        stopped.stop();
        let mut before = 1.0;
        for _ in 0..100 {
            for (a, b) in stopped.play().iter().zip(other.play()) {
                if b[0].abs() > 0.01 {
                    let gain = a[0] / b[0];
                    assert!((-0.002..0.06).contains(&(before - gain)), "{before} {gain}");
                    before = gain;
                }
            }
        }
        assert!(before < 0.5, "{before}");
    }

    #[test]
    fn each_layer_is_heard_and_can_be_silenced() {
        let place = Place::Screen(0.0);
        let gravel = |whose, hum| Kart {
            on: &GRAVEL,
            whose,
            hum,
            ..kart(0.9, place)
        };
        let of = |layer: Option<Layer>, kart: Kart, effect: Option<Effect>| {
            let mut scene = scene(&[kart]);
            // Only the layer that is listened to, then none.
            scene.taste = Taste::new(|other| match (layer, other) {
                (_, Layer::Tone | Layer::Life) => 1.0,
                (Some(layer), other) if layer == other => 1.0,
                _ => 0.0,
            });
            let mut mixer = mixer(1);
            play(&mut mixer, &scene, 1.0);
            scene.cues = effect
                .map(|effect| Cue {
                    kart: (effect != Effect::Go).then_some(0),
                    effect,
                })
                .into_iter()
                .collect();
            mixer.hear(scene.clone());
            scene.cues.clear();
            level(&play(&mut mixer, &scene, 0.4), 0)
        };
        let (player, other) = (Whose::Player, Whose::Other(1.0));
        // Echoes only repeat the others.
        for (layer, kart, effect) in [
            (Layer::OwnEngine, gravel(player, Hum::Rolling), None),
            (Layer::OtherEngines, gravel(other, Hum::Rolling), None),
            (Layer::Rolling, gravel(player, Hum::Rolling), None),
            (Layer::Grains, gravel(player, Hum::Rolling), None),
            (Layer::Drift, gravel(player, Hum::Charged), None),
            (
                Layer::Boosts,
                gravel(player, Hum::Rolling),
                Some(Effect::Boost(1.0)),
            ),
            (
                Layer::Impacts,
                gravel(player, Hum::Rolling),
                Some(Effect::Hit(1.0)),
            ),
            (
                Layer::Countdown,
                gravel(player, Hum::Rolling),
                Some(Effect::Go),
            ),
            (
                Layer::Laps,
                gravel(player, Hum::Rolling),
                Some(Effect::LastLap),
            ),
        ] {
            let (heard, silenced) = (of(Some(layer), kart, effect), of(None, kart, effect));
            assert!(heard > 1e-3, "{layer:?}: {heard}");
            assert!(silenced < 1e-5, "{layer:?}: {silenced}");
        }
    }

    #[test]
    fn tone_clears_the_sound_and_life_moves_it() {
        let of = |tone: f32, life: f32| {
            let mut scene = scene(&[kart(0.9, Place::Screen(0.0))]);
            scene.taste = Taste::new(|layer| match layer {
                Layer::Tone => tone,
                Layer::Life => life,
                _ => 1.0,
            });
            play(&mut mixer(1), &scene, 30.0).split_off(5 * 48_000)
        };
        let edge = |frames: &[Frame]| {
            let steps = frames.windows(2).map(|two| [two[1][0] - two[0][0]; 2]);
            let steps: Vec<_> = steps.collect();
            level(&steps, 0) / level(frames, 0)
        };
        assert!(edge(&of(2.0, 1.0)) > 1.3 * edge(&of(0.5, 1.0)));
        let spread = |frames: &[Frame]| {
            let levels = frames.chunks(24_000).map(|part| level(part, 0));
            let (low, high) = levels.fold((9.0_f32, 0.0_f32), |(a, b), x| (a.min(x), b.max(x)));
            high / low
        };
        let (still, lively) = (spread(&of(1.0, 0.0)), spread(&of(1.0, 1.5)));
        assert!(lively > 1.1 * still, "{still} {lively}");
    }
}
