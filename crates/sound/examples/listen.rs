//! Writes a start with ten karts, as a WAV file and with the time it took, for one view or ten:
//! `cargo run --release -p sound --example listen -- target/start.wav 1`.

use std::error::Error;
use std::time::Instant;

use glam::Vec3;
use sound::{
    Answer, BLOCK, Cue, Effect, Hum, KARTS, Kart, Mixer, Place, RATE, ROAD, SINGLE, Scene, Starter,
    TWIN, Taste, Whose,
};

const SECONDS: f32 = 30.0;

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args().nth(1).ok_or("which file?")?;
    let views = std::env::args().nth(2).map_or(Ok(KARTS), |n| n.parse())?;
    let starters: [_; KARTS] = std::array::from_fn(|kart| Starter {
        engine: if kart % 2 == 0 { &TWIN } else { &SINGLE },
        answer: Answer::Loose,
    });
    let mut mixer = Mixer::new(&starters);
    let mut samples = Vec::new();
    let mut spent = 0.0;
    for block in 0..(SECONDS * RATE as f32) as usize / BLOCK {
        let clock = (block * BLOCK) as f32 / RATE as f32 - 3.0;
        if block % 12 == 0 {
            mixer.hear(scene(clock, block, views));
        }
        let started = Instant::now();
        let frames = mixer.play();
        spent += started.elapsed().as_secs_f32();
        samples.extend(frames.into_iter().flatten());
    }
    std::fs::write(&path, wav(&samples))?;
    println!("{path}: {:.1} % of a core", 100.0 * spent / SECONDS);
    Ok(())
}

fn scene(clock: f32, block: usize, views: usize) -> Scene {
    let speed = (clock / 2.0).clamp(0.0, 1.0);
    let kart = |n: usize| Kart {
        speed,
        load: if speed < 1.0 { 1.0 } else { 0.4 },
        hum: Hum::Rolling,
        on: &ROAD,
        place: match views {
            1 => Place::Around(Vec3::new(n as f32 - 4.0, 0.0, 4.0 - n as f32)),
            _ => Place::Screen((n % 4) as f32 / 1.5 - 1.0),
        },
        whose: Whose::Player,
        view: if views == 1 { 0 } else { n },
    };
    let cue = match block / 1500 {
        _ if block % 1500 != 0 => None,
        0..=2 => Some((None, Effect::Count)),
        3 => Some((None, Effect::Go)),
        second => Some((Some(second % KARTS), Effect::Hit(0.6))),
    };
    let cues = cue.map(|(kart, effect)| Cue { kart, effect });
    Scene {
        views,
        karts: std::array::from_fn(|n| Some(kart(n))),
        cues: cues.into_iter().collect(),
        volume: 1.0,
        through: 1.0,
        taste: Taste::NEUTRAL,
    }
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut file = Vec::with_capacity(data as usize + 44);
    file.extend(b"RIFF");
    file.extend((36 + data).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend([1, 0, 2, 0]);
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 4).to_le_bytes());
    file.extend([4, 0, 16, 0]);
    file.extend(b"data");
    file.extend(data.to_le_bytes());
    let whole = samples.iter().map(|x| (x * f32::from(i16::MAX)) as i16);
    file.extend(whole.flat_map(i16::to_le_bytes));
    file
}
