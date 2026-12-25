//! Writes what a race sounds like, from races driven by bots.

mod ears;
mod echo;
mod ground;
mod motor;
mod slow;
mod synth;

use std::io::Write;
use std::sync::Arc;

use input::{Button, DriveInput, Pedal};
use sim::{BoostCause, Event, GridSize, KartEvent, Motion, Race, Tuning};
use echo::{Heard as Echoes, Room, Surroundings};
use ears::{Listener, Source};
use ground::{ROAD, TERRAINS, Wheels};
use motor::{Build, Kind, Motor};
use synth::*;
use track::Track;

const PER_TICK: usize = 400;
const WHEELS: f32 = 0.42;

#[derive(Clone, Copy, PartialEq)]
enum Mix {
    /// Every engine at the level it has alone.
    Equal,
    /// The engines share the room of one, spread as the views are.
    Shared,
}

#[derive(Clone, Copy, PartialEq)]
enum Cast {
    /// The same engine for everyone, but for its register.
    Same(Kind),
    /// One and two cylinders in turn, each built differently.
    Mixed,
}

/// What a player sets, each 1 by default.
#[derive(Clone, Copy)]
struct Sliders { engine: f32, others: f32, rolling: f32, grains: f32, effects: f32, variation: f32 }
const EVEN: Sliders = Sliders { engine: 1.0, others: 1.0, rolling: 1.0, grains: 1.0, effects: 1.0, variation: 1.0 };

struct Scene {
    sliders: Sliders,
    name: &'static str,
    karts: usize,
    /// How many of them have a view here.
    local: usize,
    cast: Cast,
    mix: Mix,
    rays: bool,
    binaural: bool,
    from: f32,
    seconds: f32,
}

fn main() {
    let folder = std::env::args().nth(1).expect("which folder?");
    std::fs::create_dir_all(&folder).unwrap();
    let scene = |name, sliders| Scene { sliders, name, karts: 10, local: 1, cast: Cast::Mixed, mix: Mix::Shared, rays: false, binaural: true, from: -3.0, seconds: 30.0 };
    let scenes = [
        scene("4-reglage-par-defaut", EVEN),
        scene("5-reglage-calme", Sliders { engine: 0.35, others: 0.3, rolling: 1.8, grains: 1.4, effects: 0.5, ..EVEN }),
        scene("6-reglage-moteurs-devant", Sliders { engine: 1.5, others: 1.6, rolling: 0.4, grains: 0.3, effects: 0.8, ..EVEN }),
    ];
    std::thread::scope(|threads| {
        threads.spawn(|| palette(&folder));
        threads.spawn(|| steady(&folder, "3a-meme-vitesse-sans-variation", 0.0));
        threads.spawn(|| steady(&folder, "3b-meme-vitesse-avec-variation", 1.0));
        threads.spawn(|| grounds(&folder));
        for s in &scenes {
            threads.spawn(|| render(&folder, s));
        }
    });
}

/// A kart that goes twice around the listener, 6 m away, from the front to the right.
fn around_you(folder: &str) {
    let ear = Listener { at: glam::Vec3::ZERO, facing: glam::Vec3::NEG_Z };
    let mut motor = Motor::new(Kind::Single, Build::of(3), 3);
    let mut source = Source::new();
    let mut out = Vec::new();
    for n in 0..(16.0 * RATE) as usize {
        let angle = n as f32 / RATE / 8.0 * std::f32::consts::TAU;
        let aim = Source::aim(&ear, glam::Vec3::new(angle.sin(), 0.0, -angle.cos()) * 6.0, 6.0);
        out.push(source.next(motor.next(0.45, 0.7, 0.0) * 0.6, &aim));
    }
    for (name, from) in [("front", 0.0), ("right", 2.0), ("back", 4.0), ("left", 6.0)] {
        let part = &out[((from + 7.7) * RATE) as usize..((from + 8.3) * RATE) as usize];
        let level = |ear: usize| 10.0 * (part.iter().map(|x| x[ear] * x[ear]).sum::<f32>() / part.len() as f32).log10();
        println!("around: {name:5} left {:.1} right {:.1} dB", level(0), level(1));
    }
    save(folder, "5-un-kart-tourne-autour-de-toi", &out, 1.0);
}

/// A minute at the same speed, where boredom shows.
fn steady(folder: &str, name: &str, much: f32) {
    let mut motor = Motor::new(Kind::Twin, Build { much, lag: 0.0, lifts: 0.0, ..Build::of(0) }, 1);
    let mut wheels = Wheels::new(1, much);
    let mut out = Vec::new();
    for _ in 0..(45.0 * RATE) as usize {
        let x = motor.next(0.95, 0.5, 0.0) * 0.34 + wheels.next(&ROAD, 0.95, 0.0) * WHEELS;
        out.push([x, x]);
    }
    let level = |x: &[[f32; 2]]| 10.0 * (x.iter().map(|x| x[0] * x[0]).sum::<f32>() / x.len() as f32).log10();
    let levels: Vec<f32> = out[RATE as usize * 3..].chunks(RATE as usize * 3).map(level).collect();
    let (low, high) = (levels.iter().copied().fold(f32::MAX, f32::min), levels.iter().copied().fold(f32::MIN, f32::max));
    println!("{name}: level of 3 s moves by {:.1} dB", high - low);
    save(folder, name, &out, 1.0);
}

/// Five seconds on each ground, sliding during one.
fn grounds(folder: &str) {
    let mut motor = Motor::new(Kind::Twin, Build::of(0), 1);
    let mut wheels = Wheels::new(1, 1.0);
    let mut shade = Filter::default();
    let mut limiter = Limiter::new();
    let mut out = Vec::new();
    for terrain in &TERRAINS {
        let from = out.len();
        for n in 0..(5.0 * RATE) as usize {
            let t = n as f32 / RATE;
            let drift = f32::from(u8::from((3.0..4.0).contains(&t)));
            let speed = 0.62 + 0.05 * t;
            let sound = wheels.next(terrain, speed, drift);
            let engine = shade.run(motor.next(speed, 0.6, 0.6 * drift), 350.0 + 1650.0 * wheels.engine.powi(2), 1.4).0;
            let x = engine * 0.34 + sound * WHEELS;
            out.push(limiter.next([x, x]));
        }
        save(folder, &format!("1-terrain-{}", terrain.name.replace(' ', "-")), &out[from..], 1.0);
    }
}

/// Each effect alone, then again to hear that it varies.
fn palette(folder: &str) {
    let mut rng = Deck::new(42);
    let mut out = Vec::new();
    let mut limiter = Limiter::new();
    let mut play = |shot: Shot, out: &mut Vec<[f32; 2]>| {
        let mut voice = Voice::new(shot, [0.5; 2], &mut rng);
        for _ in 0..((voice.length() + 0.25) * RATE) as usize {
            let x = if voice.is_over() { 0.0 } else { voice.next() };
            out.push(limiter.next([x * voice.gain[0], x * voice.gain[1]]));
        }
    };
    for shot in [Shot::Count, Shot::Count, Shot::Count, Shot::Go] {
        play(shot, &mut out);
    }
    let many = [(Shot::Hit(0.5), 10), (Shot::Boost(0.7), 6), (Shot::Landing, 6), (Shot::Fall, 4), (Shot::Back, 3)];
    for shot in many.into_iter().flat_map(|(shot, n)| std::iter::repeat_n(shot, n)) {
        play(shot, &mut out);
    }
    let mut slide = Slide::new(5);
    for n in 0..(3.4 * RATE) as usize {
        let t = n as f32 / RATE;
        let level = match t { t if t < 0.9 => 1, t if t < 2.0 => 2, t if t < 3.0 => 3, _ => 0 };
        let x = slide.next(level) * 0.45;
        out.push([x, x]);
    }
    save(folder, "2-effets-varies", &out, 1.0);
}

fn columns(views: usize) -> usize {
    match views { 0..=1 => 1, 2..=4 => 2, 5..=9 => 3, _ => 4 }
}

/// Left and right gains, from the column of the view.
fn pan(place: usize, views: usize) -> [f32; 2] {
    let columns = columns(views);
    let x = if columns == 1 { 0.0 } else { (place % columns) as f32 / (columns - 1) as f32 * 2.0 - 1.0 };
    let angle = (x * 0.6 + 1.0) * std::f32::consts::FRAC_PI_4;
    [angle.cos() * 1.414, angle.sin() * 1.414]
}

fn render(folder: &str, scene: &Scene) {
    let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
    let tuning = Tuning::default();
    let mut race = Race::new(Arc::new(track), GridSize::new(scene.karts).unwrap(), tuning);
    let mut rng = Deck::new(2024);
    let mut engines: Vec<_> = (0..scene.karts)
        .map(|i| match scene.cast {
            Cast::Same(kind) => Motor::new(kind, Build { register: 0.86 + 0.28 * ((i * 7) % 10) as f32 / 9.0, ..Build::PLAIN }, i as u32 + 1),
            Cast::Mixed => {
                let build = Build::of(i);
                // Alone, a player hears exactly what they press.
                let build = if i == 0 && scene.local == 1 { Build { lag: 0.0, lifts: 0.0, ..build } } else { build };
                Motor::new(if i % 2 == 0 { Kind::Twin } else { Kind::Single }, build, i as u32 + 1)
            },
        })
        .collect();
    let mut slides: Vec<_> = (0..scene.karts).map(|i| Slide::new(i as u32 + 1)).collect();
    let mut gains = vec![[0.0_f32; 2]; scene.karts];
    let mut wheels: Vec<_> = (0..scene.karts).map(|i| {
        let mut wheels = Wheels::new(i as u32 + 1, scene.sliders.variation);
        wheels.levels = [scene.sliders.rolling, scene.sliders.grains];
        wheels
    }).collect();
    let mut sources: Vec<_> = (0..scene.karts).map(|_| Source::new()).collect();
    let mut looking = glam::Vec3::NEG_Z;
    let mut revs = vec![Vec::new(); scene.karts];
    let mut spent = std::time::Duration::ZERO;
    let mut voices: Vec<(usize, Voice)> = Vec::new();
    let mut limiter = Limiter::new();
    let mut quiet_until = std::collections::HashMap::new();
    let mut out = Vec::new();
    let mut shots = 0;
    let mut most = 0;
    let (mut drifting, mut drifts) = (0, Vec::new());

    let around = Surroundings::new(race.track(), scene.name.contains("meuble"));
    let mut rooms: Vec<_> = (0..scene.local).map(|_| Room::new()).collect();
    let mut echoes = vec![Echoes { sides: [(0.05, 0.0); 2], ..Echoes::default() }; scene.local];
    let mut hidden = vec![false; scene.karts];
    let mut dulls = vec![(Filter::default(), 6000.0_f32); scene.karts];
    let (mut casting, mut casts) = (std::time::Duration::ZERO, 0);
    let mut before = 0.0;
    let views = scene.local as f32;
    // Together, the engines never take more room than one, and step back when there are many.
    let engine_level = match scene.mix {
        Mix::Equal => 0.34,
        Mix::Shared => 0.34 / views.sqrt() * if scene.local > 4 { 0.7 } else { 1.0 },
    };
    let shot_level = match scene.mix {
        Mix::Equal => 0.5,
        Mix::Shared => 0.5 / views.powf(0.3),
    } * scene.sliders.effects;

    while race.clock() < scene.from + scene.seconds {
        let clock = race.clock();
        let mut inputs = bots::complete(&race, &[]);
        // A bot never holds a drift for long: this one does, to hear both levels and their boosts.
        if scene.karts == 1 {
            if let Motion::Drifting { charge, .. } = race.karts().next().unwrap().1.motion() {
                let enough = if shots < 2 { 1.0 } else { 2.05 };
                inputs[0].drift = if charge.seconds() < enough { Button::Down } else { Button::Up };
            }
            if (19.0..20.0).contains(&clock) {
                inputs[0] = DriveInput { pedal: Pedal::Coast, drift: Button::Up, ..inputs[0] };
            }
        }
        if scene.rays && race.tick().count().is_multiple_of(8) {
            let started = std::time::Instant::now();
            for (i, (_, kart)) in race.karts().take(scene.local).enumerate() {
                let body = kart.body();
                echoes[i] = around.listen(body.position + glam::Vec3::Y, body.facing().cross(glam::Vec3::Y));
                casts += 1;
            }
            let ears: Vec<_> = race.karts().take(scene.local).map(|(_, k)| k.body().position + glam::Vec3::Y).collect();
            for (i, (_, kart)) in race.karts().enumerate().skip(scene.local) {
                hidden[i] = ears.iter().all(|ear| around.hides(*ear, kart.body().position + glam::Vec3::Y));
            }
            casting += started.elapsed();
            if scene.karts == 1 && clock > before { println!("{} rays {:.1} s {:.2?}", scene.name, clock + 3.0, echoes[0]); before = clock + 1.5; }
        }
        let events = race.step(|kart| inputs[kart.index()]);
        let heard: Vec<_> = race
            .karts()
            .map(|(id, kart)| {
                if id.index() < scene.local {
                    return (1.0, pan(id.index(), scene.local));
                }
                let near = race.karts().take(scene.local)
                    .map(|(_, l)| l.body().position.distance(kart.body().position))
                    .fold(f32::MAX, f32::min);
                (0.85 / (1.0 + near / 8.0) * (1.0 - near / 70.0).max(0.0), [1.0; 2])
            })
            .collect();
        let mut add = |shot, level: f32, pan: [f32; 2], kart: usize, voices: &mut Vec<(usize, Voice)>| {
            if level > 0.03 && voices.len() < 12 {
                shots += 1;
                if scene.karts == 1 { println!("{} {clock:.1} s {shot:?}", scene.name); }
                let mut voice = Voice::new(shot, if scene.binaural { [shot_level; 2] } else { pan.map(|p| p * level * shot_level) }, &mut rng);
                // The boosts of a start would all be one.
                if kart > 0 || scene.local > 1 { voice.wait(0.14 * kart as f32 / 9.0); }
                voices.push((kart, voice));
            }
        };
        for whole in [3.0, 2.0, 1.0, 0.0] {
            let was = clock + whole;
            if was <= 0.0 && race.clock() + whole > 0.0 {
                voices.push((usize::MAX, Voice::new(if whole == 0.0 { Shot::Go } else { Shot::Count }, [0.3; 2], &mut Deck::new(9))));
            }
        }
        for event in events {
            match event {
                Event::Contact { karts: [a, b], speed, .. } if speed > 1.0 => {
                    let until = quiet_until.entry((a.index(), b.index())).or_insert(-9.0);
                    if clock > *until {
                        let nearest = if heard[a.index()].0 >= heard[b.index()].0 { a } else { b };
                        let (level, pan) = heard[nearest.index()];
                        add(Shot::Hit((speed / 10.0).min(1.0)), level, pan, nearest.index(), &mut voices);
                    }
                    *until = clock + 0.25;
                }
                Event::Contact { .. } => {}
                Event::Kart(id, event) => {
                    let (level, pan) = heard[id.index()];
                    let shot = match event {
                        KartEvent::Boosted(BoostCause::Start) => Shot::Boost(tuning.start_boost),
                        KartEvent::Boosted(BoostCause::Pad) => Shot::Boost(tuning.pad_boost),
                        KartEvent::Boosted(BoostCause::Drift(sim::Boost::Small)) => Shot::Boost(tuning.small_boost),
                        KartEvent::Boosted(BoostCause::Drift(sim::Boost::Large)) => Shot::Boost(tuning.large_boost),
                        KartEvent::Landed => Shot::Landing,
                        KartEvent::Fell => Shot::Fall,
                        KartEvent::Returned => Shot::Back,
                        _ => continue,
                    };
                    add(shot, level, pan, id.index(), &mut voices);
                }
            }
        }
        let me = race.karts().next().unwrap().1.body();
        let way = if me.speed() > 4.0 { me.velocity.with_y(0.0).normalize() } else { me.facing() };
        looking = (looking + (way - looking) * (5.0 / 120.0)).normalize_or(way);
        let ear = Listener { at: me.position - looking * 5.4 + glam::Vec3::Y * 2.5, facing: looking };
        let free = ear.at.distance(me.position + glam::Vec3::Y * 0.5);
        let aims: Vec<_> = race.karts().map(|(_, k)| Source::aim(&ear, k.body().position + glam::Vec3::Y * 0.5, free)).collect();
        let states: Vec<_> = race.karts().map(|(id, kart)| {
            let i = id.index();
            let level = heard[i].0;
            let wanted = heard[i].1.map(|p| p * level);
            let charge = match kart.motion() {
                Motion::Drifting { charge, .. } => match charge.boost(&tuning) {
                    None => 1, Some(sim::Boost::Small) => 2, Some(sim::Boost::Large) => 3,
                },
                _ => 0,
            };
            let rev = match kart.motion() {
                Motion::OnGrid { .. } => 0.0,
                Motion::Airborne { .. } => kart.body().speed() / tuning.top_speed + 0.12,
                _ => kart.body().speed().abs() / tuning.top_speed,
            };
            let pushes = inputs[i].pedal == Pedal::Accelerate && kart.finished().is_none();
            // What the engine gives, so that a hill, a turn or the end of a boost is heard.
            let push = race.forces(id, inputs[i]).map_or(0.6, |f| (f.push / tuning.engine).clamp(0.0, 1.0));
            let load = if matches!(kart.motion(), Motion::OnGrid { .. }) { 0.25 } else if pushes { 0.35 + 0.65 * push } else { 0.0 };
            let slip = match kart.motion() { Motion::Drifting { .. } => 0.6, Motion::Airborne { .. } => 1.0, _ => 0.0 };
            (wanted, rev, load, charge, slip)
        }).collect();
        most = most.max(voices.len());
        match (states[0].3 > 0, drifting) {
            (true, _) => drifting += 1,
            (false, 0) => {}
            (false, n) => { drifts.push(n as f32 / 120.0); drifting = 0; }
        }
        if (0.5..6.0).contains(&clock) { for (revs, motor) in revs.iter_mut().zip(&engines) { revs.push(motor.heard_revs); } }
        let started = std::time::Instant::now();
        for _ in 0..PER_TICK {
            let mut mix = [0.0; 2];
            for (i, (wanted, rev, load, charge, slip)) in states.iter().enumerate() {
                let engine = engines[i].next(*rev, *load, *slip) * engine_level * if i < scene.local { scene.sliders.engine } else { scene.sliders.others };
                let sliding = f32::from(u8::from(*charge > 0));
                let rolling = wheels[i].next(&ROAD, *rev, sliding) * WHEELS * engine_level / 0.34;
                let hum = if *charge > 1 { slides[i].next(*charge) } else { slides[i].next(0) } * shot_level * 0.35;
                let own = engine + rolling + hum;
                if scene.binaural {
                    let shots: f32 = voices.iter_mut().filter(|(kart, _)| *kart == i).map(|(_, v)| v.next() * v.gain[0]).sum();
                    let both = sources[i].next(own + shots, &aims[i]);
                    for side in 0..2 {
                        gains[i][side] += (heard[i].0 - gains[i][side]) * 0.0004;
                        mix[side] += both[side] * gains[i][side];
                    }
                    continue;
                }
                let direct = own;
                let back = match rooms.get_mut(i) { Some(room) if scene.rays => room.next(own, &echoes[i]), _ => [0.0; 2] };
                for side in 0..2 {
                    gains[i][side] += (wanted[side] - gains[i][side]) * 0.0004;
                    mix[side] += (direct + back[side] * 0.9) * gains[i][side];
                }
            }
            for (_, voice) in voices.iter_mut().filter(|(kart, _)| !scene.binaural || *kart == usize::MAX) {
                let x = voice.next();
                mix[0] += x * voice.gain[0];
                mix[1] += x * voice.gain[1];
            }
            out.push(limiter.next(mix));
        }
        spent += started.elapsed();
        voices.retain(|(_, voice)| !voice.is_over());
    }
    if scene.karts == 10 {
        // 1 when the engines all do the same thing at the same time.
        let like = |a: &[f32], b: &[f32]| {
            let mean = |x: &[f32]| x.iter().sum::<f32>() / x.len() as f32;
            let (ma, mb) = (mean(a), mean(b));
            let sum = |f: &dyn Fn(f32, f32) -> f32| a.iter().zip(b).map(|(a, b)| f(a - ma, b - mb)).sum::<f32>();
            sum(&|a, b| a * b) / (sum(&|a, _| a * a) * sum(&|_, b| b * b)).sqrt()
        };
        // Without the slow rise that they all share.
        let quick: Vec<Vec<f32>> = revs.iter().map(|r| (60..r.len() - 60).map(|n| r[n] - r[n - 60..n + 60].iter().sum::<f32>() / 120.0).collect()).collect();
        let cruise: Vec<f32> = revs.iter().map(|r| r[400..].iter().sum::<f32>() / (r.len() - 400) as f32).collect();
        println!("{}: cycles each second in the straight {cruise:.0?}", scene.name);
        let (mut all, mut pairs) = (0.0, 0);
        for a in 0..10 { for b in 0..a { all += like(&quick[a], &quick[b]); pairs += 1; } }
        println!("{}: quick changes alike {:.2} from 0.5 to 6 s", scene.name, all / pairs as f32);
        for n in 0..3 {
            let mut at: Vec<_> = engines.iter().filter_map(|m| m.shifts.get(n)).map(|s| *s as f32 / RATE - 3.0).collect();
            at.sort_by(f32::total_cmp);
            println!("{}: change {} between {:.2} and {:.2} s", scene.name, n + 1, at[0], at[at.len() - 1]);
        }
    }
    println!("{}: {:.1} % of a core", scene.name, spent.as_secs_f32() / scene.seconds * 100.0);
    if casts > 0 { println!("{}: {casts} casts, {:.0} us each", scene.name, casting.as_secs_f32() * 1e6 / casts as f32); }
    println!("{} drifts of kart 1: {drifts:.2?}\n{}: {shots} shots, {most} at once, limiter {:.1} dB", scene.name, scene.name, 20.0 * limiter.lowest.log10());
    save(folder, scene.name, &out, 1.0);
}

fn save(folder: &str, name: &str, sound: &[[f32; 2]], gain: f32) {
    let data: Vec<u8> = sound.iter().flatten()
        .flat_map(|v| ((v * gain * 32767.0) as i16).to_le_bytes()).collect();
    let mut file = std::fs::File::create(format!("{folder}/{name}.wav")).unwrap();
    let rate = RATE as u32;
    let mut head = Vec::new();
    head.extend(b"RIFF");
    head.extend((36 + data.len() as u32).to_le_bytes());
    head.extend(b"WAVEfmt ");
    head.extend(16_u32.to_le_bytes());
    head.extend(1_u16.to_le_bytes());
    head.extend(2_u16.to_le_bytes());
    head.extend(rate.to_le_bytes());
    head.extend((rate * 4).to_le_bytes());
    head.extend(4_u16.to_le_bytes());
    head.extend(16_u16.to_le_bytes());
    head.extend(b"data");
    head.extend((data.len() as u32).to_le_bytes());
    file.write_all(&head).unwrap();
    file.write_all(&data).unwrap();

    let mono: Vec<f32> = sound.iter().map(|[l, r]| (l + r) / 2.0).collect();
    let db = |x: f32| 20.0 * x.max(1e-9).log10();
    let power = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
    let peak = sound.iter().flatten().fold(0.0_f32, |m, v| m.max(v.abs()));
    let above = |hertz: f32| {
        let mut filter = Filter::default();
        let high: Vec<f32> = mono.iter().map(|v| { let (low, band) = filter.run(*v, hertz, 1.414); v - low - band }).collect();
        db(power(&high)) - db(power(&mono))
    };
    let mut windows: Vec<f32> = mono.chunks(4800).map(|w| db(power(w))).collect();
    windows.sort_by(f32::total_cmp);
    let at = |share: f32| windows[((windows.len() - 1) as f32 * share) as usize];
    // How much of a sound repeats itself: 1 for a held note.
    let mut alike: Vec<f32> = mono.chunks(4800).skip(20).filter(|w| w.len() == 4800).map(|w| {
        (120..1600).map(|lag| {
            let (mut both, mut a, mut b) = (0.0, 0.0, 1e-12);
            for n in 0..4800 - 1600 { both += w[n] * w[n + lag]; a += w[n] * w[n]; b += w[n + lag] * w[n + lag]; }
            both / (a * b).sqrt().max(1e-9)
        }).fold(0.0, f32::max)
    }).collect();
    alike.sort_by(f32::total_cmp);
    println!("{name:30} note-like {:.2}", alike[alike.len() / 2]);
    println!("{name:30} rms {:5.1} peak {:5.1} dB, 100 ms windows p50 {:5.1} p95 {:5.1} max {:5.1}, above 200 Hz {:5.1}, above 2 kHz {:5.1}",
        db(power(&mono)), db(peak), at(0.5), at(0.95), at(1.0), above(200.0), above(2000.0));
}
