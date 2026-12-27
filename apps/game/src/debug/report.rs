//! A diagnostic to send with a bug report. It holds no name, address or code.

use std::net::{IpAddr, SocketAddr};

use serde::Serialize;
use sim::{KNOBS, Tuning};

use super::journal::{Book, Events, tell};
use super::metrics::{Metrics, Phase};
use super::value::Fact;
use crate::race::Driving;

/// Shown before anything is written.
pub const CONTENTS: &str = "Le rapport contient : version du jeu, système, carte graphique, \
taille de la fenêtre, mesures de performances, messages du programme et événements de la course. \
Il contient aussi l'enregistrement complet de la course (commandes de chaque kart) et la télémétrie \
du kart inspecté. Il ne contient ni nom, ni adresse, ni code de partie. Les messages du programme \
peuvent citer des chemins de fichiers, sans votre dossier personnel.";

#[derive(Debug, Default, Serialize)]
pub struct Machine {
    pub system: String,
    pub processor: String,
    pub graphics: String,
    pub driver: String,
    pub window: [u32; 2],
    pub memory_gib: Option<f64>,
}

#[derive(Serialize)]
struct Report<'a> {
    version: &'static str,
    build: &'static str,
    machine: &'a Machine,
    performance: Option<Performance>,
    race: Option<RaceState>,
    events: Vec<Told>,
    messages: Vec<Message<'a>>,
}

#[derive(Serialize)]
struct Performance {
    frames: usize,
    average_ms: f32,
    median_ms: f32,
    slowest_1_percent_ms: f32,
    slowest_01_percent_ms: f32,
    longest_ms: f32,
    debug_ms: f32,
    phases_ms: Vec<(&'static str, f32)>,
    slow_frames: u32,
    dropped_seconds: f32,
}

#[derive(Serialize)]
struct RaceState {
    theme: String,
    clock: f32,
    ticks: usize,
    altered_by_hand: bool,
    fingerprint: String,
    tuning: Vec<(&'static str, f32)>,
    karts: Vec<Vec<Line>>,
}

#[derive(Serialize)]
struct Line {
    name: &'static str,
    value: String,
}

#[derive(Serialize)]
struct Told {
    clock: f32,
    text: String,
}

#[derive(Serialize)]
struct Message<'a> {
    level: &'static str,
    target: &'a str,
    text: String,
    count: u32,
}

/// Hides the folder of the user, which often holds their name.
fn without_home(text: &str, home: Option<&str>) -> String {
    match home {
        Some(home) if home.len() > 1 => text.replace(home, "~"),
        _ => text.into(),
    }
}

/// Hides the addresses of computers and phones, which the network libraries write.
fn without_addresses(text: &str) -> String {
    let part_of_one = |c: char| c.is_ascii_hexdigit() || ".:[]%".contains(c);
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let same = part_of_one(first);
        let end = rest.find(|c| part_of_one(c) != same).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        let bare = word.trim_end_matches(['.', ':']);
        let is_address = bare.contains(|c: char| c.is_ascii_digit())
            && (bare.parse::<IpAddr>().is_ok() || bare.parse::<SocketAddr>().is_ok());
        if is_address {
            kept.push_str("(adresse)");
            kept.push_str(&word[bare.len()..]);
        } else {
            kept.push_str(word);
        }
        rest = after;
    }
    kept
}

pub fn write(
    machine: &Machine,
    metrics: &Metrics,
    driving: Option<&Driving>,
    events: &Events,
    book: &Book,
) -> Result<String, serde_json::Error> {
    let folders = directories::BaseDirs::new();
    let home = folders.as_ref().and_then(|f| f.home_dir().to_str());
    let performance = metrics.summary().map(|s| Performance {
        frames: metrics.frames().len(),
        average_ms: s.average,
        median_ms: s.median,
        slowest_1_percent_ms: s.slowest_1,
        slowest_01_percent_ms: s.slowest_01,
        longest_ms: s.longest,
        debug_ms: s.debug,
        phases_ms: Phase::ALL.map(|p| (p.name(), s.phases[p as usize])).into(),
        slow_frames: metrics.slow_count,
        dropped_seconds: metrics.dropped,
    });
    let race = driving.map(|driving| {
        let race = driving.race();
        RaceState {
            theme: race.track().theme().into(),
            clock: race.clock(),
            ticks: driving.tick(),
            altered_by_hand: driving
                .recording()
                .is_some_and(|r| !r.interventions().is_empty()),
            fingerprint: format!("{:016x}", race.fingerprint().to_bits()),
            tuning: values(race.tuning()),
            karts: race
                .karts()
                .map(|(id, _)| {
                    let facts = super::facts::of(driving, id, None).into_iter();
                    let line = |fact: Fact| Line {
                        name: fact.value.name(),
                        value: fact.text,
                    };
                    facts.map(line).collect()
                })
                .collect(),
        }
    });
    serde_json::to_string_pretty(&Report {
        version: crate::VERSION,
        build: if cfg!(feature = "workshop") {
            "workshop"
        } else {
            "release"
        },
        machine,
        performance,
        race,
        events: events
            .iter()
            .map(|e| Told {
                clock: e.clock,
                text: tell(&e.event),
            })
            .collect(),
        messages: book
            .iter()
            .map(|line| Message {
                level: line.level.as_str(),
                target: &line.target,
                text: without_addresses(&without_home(&line.message, home)),
                count: line.count,
            })
            .collect(),
    })
}

pub fn values(tuning: &Tuning) -> Vec<(&'static str, f32)> {
    KNOBS.iter().map(|k| (k.name, (k.get)(tuning))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_the_user_is_hidden() {
        let hide = |home| without_home("no /home/ana/a.ron, /home/ana/b.ron", home);
        assert_eq!(hide(Some("/home/ana")), "no ~/a.ron, ~/b.ron");
        for home in [None, Some("/"), Some("")] {
            assert_eq!(hide(home), "no /home/ana/a.ron, /home/ana/b.ron");
        }
    }

    #[test]
    fn addresses_are_hidden() {
        for (written, told) in [
            ("from 192.168.1.20:53282.", "from (adresse)."),
            ("host=10.0.0.7, up", "host=(adresse), up"),
            ("[fe80::1]:80 and 2001:db8::5", "(adresse) and (adresse)"),
            (
                "net::station at 12.5 ms, v1.2.3",
                "net::station at 12.5 ms, v1.2.3",
            ),
            ("a bad::face, é", "a bad::face, é"),
        ] {
            assert_eq!(without_addresses(written), told);
        }
    }
}
