//! What the race and the program told.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use bevy::log::tracing::field::{Field, Visit};
use bevy::log::tracing::{Event as Record, Subscriber};
use bevy::log::tracing_subscriber::Layer;
use bevy::log::tracing_subscriber::layer::Context;
use bevy::log::{BoxedLayer, Level};
use bevy::prelude::{App, Resource};
use sim::{Boost, BoostCause, Event, KartEvent, KartId, Side};

use crate::race::Happened;

const EVENTS: usize = 1000;
const LINES: usize = 300;

#[derive(Debug, Default, Resource)]
pub struct Events(VecDeque<Happened>);

impl Events {
    pub fn add(&mut self, event: Happened) {
        if self.0.len() == EVENTS {
            self.0.pop_front();
        }
        self.0.push_back(event);
    }

    /// Forgets what has not happened yet, after going back in the race.
    pub fn go_back(&mut self, clock: f32) {
        self.0.retain(|event| event.clock <= clock);
    }

    /// From the latest.
    pub fn iter(&self) -> impl Iterator<Item = &Happened> {
        self.0.iter().rev()
    }
}

pub fn concerns(event: &Event, kart: KartId) -> bool {
    match event {
        Event::Kart(id, _) => *id == kart,
        Event::Contact { karts, .. } => karts.contains(&kart),
    }
}

pub fn tell(event: &Event) -> String {
    let (kart, event) = match event {
        Event::Contact { karts, speed, .. } => {
            let [a, b] = karts.map(|id| id.index() + 1);
            return format!("Karts {a} et {b} : contact à {speed:.1} m/s");
        }
        Event::Kart(kart, event) => (kart.index() + 1, event),
    };
    let size = |boost: &Boost| match boost {
        Boost::Small => "petit",
        Boost::Large => "grand",
    };
    let what = match event {
        KartEvent::Boosted(BoostCause::Start) => "boost de départ".into(),
        KartEvent::Boosted(BoostCause::Pad) => "boost d'une bande".into(),
        KartEvent::Boosted(BoostCause::Drift(boost)) => format!("{} boost", size(boost)),
        KartEvent::DriftStarted(Side::Left) => "dérapage à gauche".into(),
        KartEvent::DriftStarted(Side::Right) => "dérapage à droite".into(),
        KartEvent::DriftEnded(None) => "fin de dérapage, sans boost".into(),
        KartEvent::DriftEnded(Some(boost)) => format!("fin de dérapage, {} boost", size(boost)),
        KartEvent::Struck(speed) => format!("heurte un mur à {speed:.1} m/s"),
        KartEvent::LeftGround => "décolle".into(),
        KartEvent::Landed => "atterrit".into(),
        KartEvent::Fell => "tombe".into(),
        KartEvent::PutBack => "ne peut plus rouler, revient sur la route".into(),
        KartEvent::Returned => "repart".into(),
        KartEvent::Lap(laps) => format!("passe la ligne, {laps} tour(s) fait(s)"),
        KartEvent::Finished => "arrive".into(),
    };
    format!("Kart {kart} : {what}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub level: Level,
    pub target: String,
    pub message: String,
    pub count: u32,
}

/// Messages of the program. The same message is kept once, with how often it came.
#[derive(Debug, Default)]
pub struct Book(VecDeque<Line>);

impl Book {
    pub fn add(&mut self, level: Level, target: &str, message: String) {
        let same = |line: &Line| line.message == message && line.target == target;
        let count = match self.0.iter().position(same) {
            Some(place) => self.0.remove(place).map_or(0, |line| line.count),
            None => 0,
        };
        if self.0.len() == LINES {
            self.0.pop_front();
        }
        self.0.push_back(Line {
            level,
            target: target.into(),
            message,
            count: count + 1,
        });
    }

    /// From the latest.
    pub fn iter(&self) -> impl Iterator<Item = &Line> {
        self.0.iter().rev()
    }
}

/// Filled from any thread.
#[derive(Clone, Debug, Default, Resource)]
pub struct Logs(Arc<Mutex<Book>>);

impl Logs {
    pub fn with<T>(&self, use_book: impl FnOnce(&mut Book) -> T) -> T {
        use_book(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// For [`LogPlugin::custom_layer`](bevy::log::LogPlugin::custom_layer).
pub fn layer(app: &mut App) -> Option<BoxedLayer> {
    let logs = Logs::default();
    app.insert_resource(logs.clone());
    Some(Box::new(Keep(logs)))
}

struct Keep(Logs);

impl<S: Subscriber> Layer<S> for Keep {
    fn on_event(&self, record: &Record<'_>, _: Context<'_, S>) {
        struct Message(String);
        impl Visit for Message {
            fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let about = record.metadata();
        // More detailed levels are filtered for the terminal only.
        if *about.level() > Level::INFO {
            return;
        }
        let mut message = Message(String::new());
        record.record(&mut message);
        self.0
            .with(|book| book.add(*about.level(), about.target(), message.0));
    }
}

#[cfg(test)]
mod tests {
    use bevy::log::tracing;
    use bevy::log::tracing_subscriber::{Registry, prelude::*};
    use bevy::math::Vec3;
    use sim::GridSize;

    use super::*;

    fn happened(clock: f32) -> Happened {
        let event = Event::Contact {
            karts: karts(),
            normal: Vec3::X,
            speed: 3.0,
        };
        Happened { clock, event }
    }

    fn karts() -> [KartId; 2] {
        let ids: Vec<_> = GridSize::new(3)
            .into_iter()
            .flat_map(GridSize::karts)
            .collect();
        [ids[0], ids[2]]
    }

    #[test]
    fn events_are_limited_and_follow_the_race_back() {
        let mut events = Events::default();
        for clock in 0..EVENTS + 10 {
            events.add(happened(clock as f32));
        }
        assert_eq!(events.iter().count(), EVENTS);
        events.go_back(500.0);
        assert_eq!(events.iter().next(), Some(&happened(500.0)));
        assert_eq!(events.iter().last(), Some(&happened(10.0)));
    }

    #[test]
    fn events_are_told_with_the_number_of_the_kart() {
        let [first, third] = karts();
        let kart = |event| Event::Kart(third, event);
        for (event, told) in [
            (happened(0.0).event, "Karts 1 et 3 : contact à 3.0 m/s"),
            (
                kart(KartEvent::Boosted(BoostCause::Drift(Boost::Large))),
                "Kart 3 : grand boost",
            ),
            (
                kart(KartEvent::DriftEnded(Some(Boost::Small))),
                "Kart 3 : fin de dérapage, petit boost",
            ),
            (
                kart(KartEvent::DriftStarted(Side::Left)),
                "Kart 3 : dérapage à gauche",
            ),
            (
                kart(KartEvent::Lap(2)),
                "Kart 3 : passe la ligne, 2 tour(s) fait(s)",
            ),
        ] {
            assert_eq!(tell(&event), told);
        }
        assert!(concerns(&happened(0.0).event, first));
        assert!(concerns(&kart(KartEvent::Fell), third));
        assert!(!concerns(&kart(KartEvent::Fell), first));
    }

    #[test]
    fn the_same_message_is_counted() {
        let mut book = Book::default();
        for (target, message) in [("a", "x"), ("a", "y"), ("b", "x"), ("a", "x")] {
            book.add(Level::WARN, target, message.into());
        }
        let lines: Vec<_> = book
            .iter()
            .map(|l| (l.target.as_str(), l.message.as_str(), l.count))
            .collect();
        assert_eq!(lines, [("a", "x", 2), ("b", "x", 1), ("a", "y", 1)]);
        for number in 0..LINES + 5 {
            book.add(Level::INFO, "a", number.to_string());
        }
        assert_eq!(book.iter().count(), LINES);
    }

    #[test]
    fn messages_of_the_program_are_kept() {
        let mut app = App::new();
        assert!(layer(&mut app).is_some());
        let logs = app.world().resource::<Logs>().clone();
        let subscriber = Registry::default().with(Keep(logs.clone()));
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!(cause = "test", "the track {} is missing", 4);
            tracing::debug!("too detailed");
        });
        let lines: Vec<Line> = logs.with(|book| book.iter().cloned().collect());
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].message, "the track 4 is missing");
        assert_eq!(lines[0].level, Level::ERROR);
    }
}
