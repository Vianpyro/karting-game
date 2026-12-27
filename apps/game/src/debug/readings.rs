//! Reads the values that are shown, and only those.

use std::collections::VecDeque;
use std::fmt::Display;

use bevy::diagnostic::{DiagnosticsStore, SystemInformationDiagnosticsPlugin as Sysinfo};
use bevy::ecs::entity::Entities;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use net::station::Road;
use net::station::online::Traffic;
use sim::TICKS_PER_SECOND;

use super::control::{Inspected, Obey, budget};
use super::facts;
use super::metrics::{Cost, FrameRate, Metrics};
use super::preferences::{Mode, Preferences};
use super::sensors::Sensors;
use super::value::{Fact, Source, Value};
use crate::pace::Pace;
use crate::phones::Phones;
use crate::race::{Driving, Inputs, input_of};
use crate::table::{Server, Standing, Table};

/// Keeps [`Readings`] up to date.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Read;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Readings>()
        .init_resource::<Sensors>()
        .add_systems(Update, read.in_set(Read).after(Obey));
}

/// Seconds between two readings, which could not be read any faster.
const REFRESH: f32 = 0.1;

/// The last reading of each source, empty while nobody looks at it.
#[derive(Debug, Default, Resource)]
pub struct Readings([Vec<Fact>; Source::ALL.len()]);

impl Readings {
    pub fn of(&self, source: Source) -> &[Fact] {
        &self.0[source as usize]
    }

    /// None when there is nothing to read, such as the speed of a kart without a race.
    pub fn get(&self, value: Value) -> Option<&str> {
        let mut facts = self.of(value.source()).iter();
        let fact = facts.find(|fact| fact.value == value)?;
        Some(&fact.text)
    }
}

#[derive(SystemParam)]
struct LookedAt<'w> {
    preferences: Res<'w, Preferences>,
    mode: Res<'w, Mode>,
}

impl LookedAt<'_> {
    fn holds(&self, source: Source) -> bool {
        let mut pins = self.preferences.pins().iter();
        pins.any(|value| value.source() == source)
            || self.preferences.is_visible(source.tool(), *self.mode)
    }
}

#[derive(Default)]
struct Past {
    read_at: f32,
    trend: Trend,
}

fn read(
    mut readings: ResMut<Readings>,
    looked_at: LookedAt,
    time: Res<Time<Real>>,
    cost: Res<Cost>,
    origins: Origins,
    mut sensors: ResMut<Sensors>,
    mut past: Local<Past>,
) {
    let _cost = cost.measure();
    let now = time.elapsed_secs();
    let due = now - past.read_at >= REFRESH;
    if due {
        past.read_at = now;
    }
    for source in Source::ALL {
        if !looked_at.holds(source) {
            if source == Source::Computer && sensors.is_reading() {
                sensors.stop();
            }
            if !readings.of(source).is_empty() {
                readings.0[source as usize].clear();
            }
        } else if due || readings.of(source).is_empty() {
            let facts = match source {
                Source::Race => origins.race(),
                Source::Kart => origins.kart(),
                Source::Performance => origins.performance(),
                Source::Computer => origins.computer(&mut sensors),
                Source::Network => origins.network(&mut past.trend, now),
            };
            if readings.of(source) != facts {
                readings.0[source as usize] = facts;
            }
        }
    }
}

#[derive(SystemParam)]
struct Origins<'w> {
    driving: Option<Res<'w, Driving>>,
    inputs: Option<Res<'w, Inputs>>,
    inspected: Res<'w, Inspected>,
    metrics: Res<'w, Metrics>,
    rate: Res<'w, FrameRate>,
    pace: Res<'w, Pace>,
    diagnostics: Option<Res<'w, DiagnosticsStore>>,
    adapter: Option<Res<'w, RenderAdapterInfo>>,
    entities: &'w Entities,
    meshes: Option<Res<'w, Assets<Mesh>>>,
    images: Option<Res<'w, Assets<Image>>>,
    table: Option<Res<'w, Table>>,
    server: Option<Res<'w, Server>>,
    phones: Option<Res<'w, Phones>>,
}

fn fact(value: Value, text: impl Display) -> Fact {
    Fact {
        value,
        text: text.to_string(),
    }
}

fn known(text: Option<String>) -> String {
    text.unwrap_or_else(|| "indisponible".into())
}

fn lead(ticks: usize) -> String {
    let time = 1e3 * ticks as f32 / TICKS_PER_SECOND as f32;
    format!("{time:.0} ms ({ticks} ticks)")
}

fn shared_out(roads: impl Iterator<Item = Road>) -> String {
    let (direct, relayed): (Vec<_>, Vec<_>) = roads.partition(|road| *road == Road::Direct);
    format!(
        "{} en direct, {} par le serveur",
        direct.len(),
        relayed.len()
    )
}

impl Origins<'_> {
    fn race(&self) -> Vec<Fact> {
        let Some(driving) = self.driving.as_deref() else {
            return Vec::new();
        };
        let (race, recording) = (driving.race(), driving.recording());
        let track = race.track();
        let tick = match recording {
            Some(recording) => format!("{} / {}", driving.tick(), recording.len()),
            None => driving.tick().to_string(),
        };
        vec![
            fact(Value::Clock, format!("{:.3} s", race.clock())),
            fact(Value::Tick, tick),
            fact(
                Value::Track,
                format!("{}, {:.1} m", track.theme(), track.length()),
            ),
            fact(
                Value::Fingerprint,
                format!("{:016x}", race.fingerprint().to_bits()),
            ),
            fact(
                Value::ByHand,
                recording.map_or(0, |r| r.interventions().len()),
            ),
        ]
    }

    fn kart(&self) -> Vec<Fact> {
        let (Some(driving), Some(inputs)) = (self.driving.as_deref(), self.inputs.as_deref())
        else {
            return Vec::new();
        };
        let Some(kart) = self.inspected.among(driving.race()) else {
            return Vec::new();
        };
        facts::of(driving, kart, Some(input_of(driving, inputs, kart)))
    }

    fn performance(&self) -> Vec<Fact> {
        let (Some(driving), Some(summary)) = (self.driving.as_deref(), self.metrics.summary())
        else {
            return Vec::new();
        };
        let goal = budget(driving.views().len(), &self.pace);
        let ms = |value: f32| format!("{value:.2} ms");
        let rate = |value: f32| format!("{value:.2} ms  ({:.0} images/s)", 1e3 / value);
        let [before, simulation, game, after, drawing] = summary.phases.map(ms);
        vec![
            fact(Value::Average, rate(summary.average)),
            fact(Value::Median, rate(summary.median)),
            fact(Value::Slowest1, rate(summary.slowest_1)),
            fact(Value::Slowest01, rate(summary.slowest_01)),
            fact(Value::Longest, ms(summary.longest)),
            fact(
                Value::SlowFrames,
                format!("{} au-delà de {goal:.2} ms", self.metrics.slow_count),
            ),
            fact(Value::DebugCost, ms(summary.debug)),
            fact(Value::Before, before),
            fact(Value::Simulation, simulation),
            fact(Value::Game, game),
            fact(Value::After, after),
            fact(Value::Drawing, drawing),
            fact(Value::Ticks, format!("{:.2}", summary.ticks)),
            fact(Value::Dropped, format!("{:.2} s", self.metrics.dropped)),
        ]
    }

    fn computer(&self, sensors: &mut Sensors) -> Vec<Fact> {
        let card = self.adapter.as_deref();
        let heat = sensors.read(card.map_or("", |card| &card.device_pci_bus_id));
        let degrees = |heat: Option<f32>| known(heat.map(|heat| format!("{heat:.0} °C")));
        let measure = |path| self.diagnostics.as_deref()?.get(path)?.value();
        let waiting = || "en attente".to_owned();
        let [meshes, images] = [
            self.meshes.as_deref().map_or(0, Assets::len),
            self.images.as_deref().map_or(0, Assets::len),
        ];
        vec![
            fact(
                Value::FrameRate,
                self.rate.get().map_or_else(waiting, |r| format!("{r:.0}")),
            ),
            fact(
                Value::ProcessorHeat,
                heat.map_or_else(waiting, |heat| degrees(heat.processor)),
            ),
            fact(
                Value::GraphicsHeat,
                heat.map_or_else(waiting, |heat| degrees(heat.graphics)),
            ),
            fact(
                Value::ProcessorLoad,
                measure(&Sysinfo::SYSTEM_CPU_USAGE)
                    .map_or_else(waiting, |load| format!("{load:.0} %")),
            ),
            fact(
                Value::Memory,
                measure(&Sysinfo::PROCESS_MEM_USAGE)
                    .map_or_else(waiting, |used| format!("{used:.2} Gio")),
            ),
            fact(
                Value::Contents,
                format!("{}, {meshes}, {images}", self.entities.count_spawned()),
            ),
        ]
    }

    fn network(&self, trend: &mut Trend, now: f32) -> Vec<Fact> {
        let table = self.table.as_deref();
        let mut facts = Vec::new();
        match table.and_then(Table::traffic) {
            None => trend.0.clear(),
            Some(traffic) => {
                let flow = trend.follow(now, traffic);
                facts.push(fact(
                    Value::Ping,
                    format!("{:.0} ms", traffic.ping.as_secs_f32() * 1e3),
                ));
                facts.extend([
                    fact(Value::Lost, format!("{:.1} %", flow.lost * 100.0)),
                    fact(Value::States, format!("{:.0} /s", flow.states)),
                    fact(Value::Received, format!("{:.0} kbit/s", flow.received)),
                    fact(Value::Sent, format!("{:.0} kbit/s", flow.sent)),
                ]);
                if let Some(prediction) = self.driving.as_deref().and_then(Driving::prediction) {
                    let ticks = prediction.lead();
                    facts.extend([
                        fact(Value::Lead, lead(ticks)),
                        fact(
                            Value::Correction,
                            format!("{:.0} cm", prediction.correction() * 100.0),
                        ),
                    ]);
                }
            }
        }
        if let Some(table) = table {
            let room = match table.standing() {
                Standing::Home => "sur cet ordinateur",
                Standing::Connecting => "connexion en cours",
                Standing::In(_) => "en ligne",
                Standing::Refused(_) => "refusé",
            };
            facts.push(fact(Value::Room, room));
        }
        let server = self.server.as_deref().map_or("aucun", |server| &server.0);
        facts.push(fact(Value::Server, server));
        if let Some(phones) = self.phones.as_deref() {
            let connected = phones.0.connected();
            let roads = connected.iter().filter_map(|phone| phones.0.road(*phone));
            facts.push(fact(Value::Phones, shared_out(roads)));
        }
        facts
    }
}

/// The traffic of the last seconds.
#[derive(Default)]
struct Trend(VecDeque<(f32, Traffic)>);

/// Per second, except for what is lost.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Flow {
    /// Share of the packets sent.
    lost: f32,
    states: f32,
    /// In kilobits.
    received: f32,
    sent: f32,
}

impl Trend {
    const SECONDS: f32 = 5.0;

    fn follow(&mut self, now: f32, traffic: Traffic) -> Flow {
        // A new connection counts from zero again.
        let is_new = |(_, last): &(f32, Traffic)| traffic.bytes_received < last.bytes_received;
        if self.0.back().is_some_and(is_new) {
            self.0.clear();
        }
        self.0.push_back((now, traffic));
        while self
            .0
            .front()
            .is_some_and(|(at, _)| now - at > Self::SECONDS)
        {
            self.0.pop_front();
        }
        let Some((at, first)) = self.0.front().filter(|(at, _)| *at < now) else {
            return Flow::default();
        };
        let gained =
            |count: fn(&Traffic) -> u64| count(&traffic).saturating_sub(count(first)) as f32;
        let per_second = |count| gained(count) / (now - at);
        Flow {
            lost: gained(|t| t.packets_lost) / gained(|t| t.packets_sent).max(1.0),
            states: per_second(|t| t.states_received),
            received: per_second(|t| t.bytes_received) * 8.0 / 1e3,
            sent: per_second(|t| t.bytes_sent) * 8.0 / 1e3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn traffic(sent: u64, lost: u64) -> Traffic {
        Traffic {
            packets_sent: sent,
            packets_lost: lost,
            bytes_sent: sent * 100,
            bytes_received: sent * 200,
            states_received: sent * 2,
            ..Traffic::default()
        }
    }

    #[test]
    fn values_are_told_in_words() {
        assert_eq!(known(None), "indisponible");
        assert_eq!(known(Some("61 °C".into())), "61 °C");
        assert_eq!(lead(6), "50 ms (6 ticks)");
        let roads = [Road::Direct, Road::Relayed, Road::Direct];
        assert_eq!(
            shared_out(roads.into_iter()),
            "2 en direct, 1 par le serveur"
        );
    }

    #[test]
    fn a_flow_is_the_one_of_the_last_seconds() {
        let mut trend = Trend::default();
        assert_eq!(trend.follow(0.0, traffic(1000, 900)), Flow::default());
        let flow = trend.follow(2.0, traffic(1100, 910));
        let expected = Flow {
            lost: 0.1,
            states: 100.0,
            received: 80.0,
            sent: 40.0,
        };
        assert_eq!(flow, expected);
        let later = trend.follow(6.0, traffic(1300, 910));
        assert_eq!((later.lost, later.states), (0.0, 100.0));
    }

    #[test]
    fn a_new_connection_starts_again() {
        let mut trend = Trend::default();
        trend.follow(0.0, traffic(1000, 10));
        assert_eq!(trend.follow(1.0, traffic(5, 0)), Flow::default());
        assert_eq!(trend.follow(2.0, traffic(10, 0)).states, 10.0);
    }
}
