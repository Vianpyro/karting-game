//! Changes the race by hand: time, places and values. Runs without a window.

use std::fs;
use std::path::Path;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use replay::{Intervention, MAX_TICKS, Recording, Setup, Timeline};
use sim::{GridSize, KNOBS, KartId, Tuning};

use super::command::{Action, Command};
use super::control::{Inspected, Obey, ReadKeys, Replies};
use super::files::Folders;
use super::journal::Events;
use super::report::values;
use crate::Screen;
use crate::race::{Advance, Begin, Driving, Happened, Inputs, Show};

pub const SPEEDS: std::ops::RangeInclusive<f32> = 0.05..=4.0;
/// Ten seconds of race.
const MOST_STEPS: u32 = 1200;
/// Larger than the longest recording.
pub const MOST_BYTES: u64 = 67_108_864;
const TRACK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tracks/house.toml");

pub fn plugin(app: &mut App) {
    app.init_resource::<Bench>()
        .add_systems(PreUpdate, read_keys.in_set(ReadKeys))
        .add_systems(
            FixedUpdate,
            advance
                .in_set(Advance)
                .before(crate::race::advance)
                .run_if(resource_exists::<Driving>),
        )
        .add_systems(Update, obey.in_set(Obey))
        .add_systems(OnEnter(Screen::Race), replace.after(Begin).before(Show))
        .add_systems(OnExit(Screen::Race), let_go);
}

/// Where the next ticks come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Players,
    Recording,
}

/// What was asked, and not yet applied.
#[derive(Default, Resource)]
pub struct Bench {
    source: Source,
    /// The values wanted, applied at the next tick and kept from one race to the next.
    tuning: Option<Tuning>,
    undo: Vec<Tuning>,
    places: Vec<(KartId, f32)>,
    held: Vec<KartId>,
    /// Replaces the race about to start.
    next: Option<(Timeline, Source)>,
}

impl Bench {
    pub fn source(&self) -> Source {
        self.source
    }

    pub fn is_held(&self, kart: KartId) -> bool {
        self.held.contains(&kart)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Those the next tick will run with.
    pub fn values(&self, driving: &Driving) -> Tuning {
        match self.source {
            Source::Players if driving.recording().is_some() => {
                self.tuning.unwrap_or(*driving.race().tuning())
            }
            _ => *driving.race().tuning(),
        }
    }

    /// Whether something was asked that the race of a room does not allow.
    fn is_wanted(&self, driving: &Driving) -> bool {
        self.values(driving) != *driving.race().tuning()
            || !self.places.is_empty()
            || !self.held.is_empty()
    }

    fn tune(&mut self, now: Tuning, wanted: Tuning) {
        if now != wanted {
            self.undo.push(now);
            self.tuning = Some(wanted);
        }
    }

    fn changes(&mut self, now: &Tuning) -> Vec<Intervention> {
        let wanted = self.tuning.filter(|wanted| wanted != now);
        let places = self.places.drain(..);
        wanted
            .map(Intervention::Tune)
            .into_iter()
            .chain(places.map(|(kart, distance)| Intervention::Place { kart, distance }))
            .chain(self.held.iter().map(|kart| Intervention::Hold(*kart)))
            .collect()
    }
}

fn advance(
    mut driving: ResMut<Driving>,
    inputs: Res<Inputs>,
    mut bench: ResMut<Bench>,
    mut time: ResMut<Time<Virtual>>,
    mut happened: MessageWriter<Happened>,
) {
    if driving.timeline().is_none()
        && (!bench.is_wanted(&driving) || driving.take_apart().is_none())
    {
        return;
    }
    // The race started again while an earlier one was being watched.
    if driving.recording().is_some_and(Recording::is_empty) {
        bench.source = Source::Players;
    }
    let events = driving.tinker(|timeline| match bench.source {
        Source::Players => {
            let changes = bench.changes(timeline.race().tuning());
            let asked = bots::complete(timeline.race(), &inputs.0);
            timeline.drive(&asked, &changes)
        }
        Source::Recording => timeline.replay().unwrap_or_else(|| {
            time.pause();
            Vec::new()
        }),
    });
    happened.write_batch(events);
}

fn replace(mut commands: Commands, mut bench: ResMut<Bench>, mut next: ResMut<NextState<Screen>>) {
    bench.source = Source::Players;
    if let Some((timeline, source)) = bench.next.take() {
        bench.source = source;
        commands.insert_resource(Driving::workshop(timeline));
        // Without a player, the race would have been refused.
        next.reset();
    }
}

fn let_go(mut bench: ResMut<Bench>, mut time: ResMut<Time<Virtual>>) {
    time.unpause();
    time.set_relative_speed(1.0);
    bench.held.clear();
    bench.places.clear();
}

/// F5 pauses, F6 runs one tick, F7 goes back one second.
fn read_keys(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Virtual>>,
    driving: Option<Res<Driving>>,
    mut commands: MessageWriter<Command>,
) {
    let Some(driving) = driving else { return };
    if keys.just_pressed(KeyCode::F5) {
        commands.write(Command::Act(if time.is_paused() {
            Action::Resume
        } else {
            Action::Pause
        }));
    }
    if keys.just_pressed(KeyCode::F6) {
        commands.write(Command::Act(Action::Step(1)));
    }
    if keys.just_pressed(KeyCode::F7) {
        let second = sim::TICKS_PER_SECOND as usize;
        let tick = driving.tick().saturating_sub(second);
        commands.write(Command::Act(Action::Seek(tick)));
    }
}

pub(super) const ELSEWHERE: &str =
    "Le serveur décide de cette course, qui ne peut pas être modifiée.";
const NOT_DRIVING: &str = "Un enregistrement est rejoué. « conduire » rend la main, et oublie \
la suite.";

fn obey(
    mut commands: MessageReader<Command>,
    mut shop: Shop,
    mut replies: ResMut<Replies>,
    mut driving: Option<ResMut<Driving>>,
    mut next: ResMut<NextState<Screen>>,
) {
    for command in commands.read() {
        let Command::Act(action) = command else {
            continue;
        };
        let starts = match action {
            Action::Open(path) => Some(open(path)),
            Action::Grid(grid) => Some(restart(driving.as_deref(), &shop.bench, Some(*grid), None)),
            Action::ReloadTrack => Some(
                fs::read_to_string(TRACK)
                    .map_err(|e| format!("{TRACK} : {e}"))
                    .and_then(|text| restart(driving.as_deref(), &shop.bench, None, Some(text))),
            ),
            _ => None,
        };
        match starts {
            Some(Ok(start)) => {
                shop.bench.next = Some((start.timeline, start.source));
                next.set(Screen::Race);
                replies.say(start.told);
                continue;
            }
            Some(Err(refusal)) => {
                replies.say(refusal);
                continue;
            }
            None => {}
        }
        let Some(driving) = driving.as_deref_mut() else {
            replies.say("Aucune course n'est en cours.");
            continue;
        };
        match shop.act(action, driving) {
            Ok(told) if told.is_empty() => {}
            Ok(told) | Err(told) => replies.say(told),
        }
    }
}

struct Start {
    timeline: Timeline,
    source: Source,
    told: String,
}

fn open(path: &Path) -> Result<Start, String> {
    let refused = |e: &dyn std::fmt::Display| format!("{} : {e}", path.display());
    let size = fs::metadata(path).map_err(|e| refused(&e))?.len();
    if size > MOST_BYTES {
        return Err(refused(&"fichier trop grand"));
    }
    let bytes = fs::read(path).map_err(|e| refused(&e))?;
    let recording = Recording::decode(&bytes).map_err(|e| refused(&e))?;
    if recording.is_empty() {
        return Err(refused(&"enregistrement vide"));
    }
    let (timeline, divergence) = Timeline::open(recording);
    let told = match divergence {
        None => "Enregistrement ouvert, rejoué à l'identique.".into(),
        Some(d) => format!(
            "Enregistrement ouvert, mais différent dès la seconde {}. Il vient sans doute d'une \
             autre version.",
            d.second
        ),
    };
    Ok(Start {
        timeline,
        source: Source::Recording,
        told,
    })
}

fn restart(
    driving: Option<&Driving>,
    bench: &Bench,
    grid: Option<GridSize>,
    track: Option<String>,
) -> Result<Start, String> {
    let driving = driving.ok_or("Aucune course n'est en cours.")?;
    let setup = driving.recording().ok_or(ELSEWHERE)?.setup();
    let source = track.as_deref().unwrap_or(setup.source());
    let grid = grid.unwrap_or(setup.grid());
    let setup = Setup::new(source, grid, bench.values(driving), setup.items())
        .map_err(|e| e.to_string())?;
    Ok(Start {
        timeline: Timeline::new(setup),
        source: Source::Players,
        told: format!("Nouvelle course à {} kart(s).", grid.get()),
    })
}

/// What an action changes, other than the race.
#[derive(SystemParam)]
struct Shop<'w> {
    bench: ResMut<'w, Bench>,
    inspected: ResMut<'w, Inspected>,
    events: ResMut<'w, Events>,
    time: ResMut<'w, Time<Virtual>>,
    fixed: ResMut<'w, Time<Fixed>>,
    folders: Option<Res<'w, Folders>>,
}

impl Shop<'_> {
    fn act(&mut self, action: &Action, driving: &mut Driving) -> Result<String, String> {
        let kart = |index: usize| {
            let found = driving.race().grid().karts().nth(index);
            found.ok_or_else(|| format!("Il n'y a pas de kart {}.", index + 1))
        };
        if driving.recording().is_none() && !matches!(action, Action::ExportTuning) {
            return Err(ELSEWHERE.into());
        }
        let source = self.bench.source;
        let driven = || match source {
            Source::Players => Ok(()),
            Source::Recording => Err(NOT_DRIVING.to_owned()),
        };
        match action {
            Action::Pause => self.time.pause(),
            Action::Resume => self.time.unpause(),
            Action::Step(ticks) => {
                self.time.pause();
                let step = self.fixed.timestep();
                self.fixed
                    .accumulate_overstep(step * (*ticks).min(MOST_STEPS));
            }
            Action::Speed(speed) => {
                let speed = speed.clamp(*SPEEDS.start(), *SPEEDS.end());
                self.time.set_relative_speed(speed);
                return Ok(format!("Vitesse × {speed}."));
            }
            Action::Seek(tick) => {
                if driving.tick() > MAX_TICKS {
                    return Err("La course dépasse la durée enregistrée.".into());
                }
                self.time.pause();
                driving.seek(*tick);
                self.events.go_back(driving.race().clock());
                self.bench.source = Source::Recording;
            }
            Action::Watch => {
                self.bench.source = Source::Recording;
                self.time.unpause();
            }
            Action::TakeOver => {
                // Those of the past, rather than the last ones chosen.
                self.bench.tuning = Some(*driving.race().tuning());
                self.bench.source = Source::Players;
                self.time.unpause();
            }
            Action::Place {
                kart: index,
                distance,
            } => {
                driven()?;
                let kart = kart(*index)?;
                self.bench.places.retain(|(other, _)| *other != kart);
                self.bench.places.push((kart, *distance));
                self.inspected.choose(kart);
                return Ok(format!("Kart {} posé à {distance} m.", index + 1));
            }
            Action::Hold(index) => {
                driven()?;
                let kart = kart(*index)?;
                let held = self.bench.held.len();
                self.bench.held.retain(|other| *other != kart);
                if self.bench.held.len() < held {
                    return Ok(format!("Kart {} libéré.", index + 1));
                }
                self.bench.held.push(kart);
                return Ok(format!("Kart {} figé.", index + 1));
            }
            Action::Tune(wanted) => {
                driven()?;
                let now = self.bench.values(driving);
                self.bench.tune(now, *wanted);
            }
            Action::TuneOne(knob, value) => {
                driven()?;
                let now = self.bench.values(driving);
                let mut wanted = *now;
                (knob.set)(&mut wanted, *value);
                self.bench
                    .tune(now, Tuning::new(wanted).map_err(|e| e.to_string())?);
                return Ok(format!("{} = {value}", knob.name));
            }
            Action::Untune => {
                driven()?;
                self.bench.tuning = Some(self.bench.undo.pop().ok_or("Rien à annuler.")?);
            }
            Action::ResetTuning => {
                driven()?;
                let now = self.bench.values(driving);
                self.bench.tune(now, Tuning::default());
            }
            Action::ExportTuning => {
                let folders = self
                    .folders
                    .as_deref()
                    .ok_or("Le système n'indique aucun dossier.")?;
                let text = tuning_text(&self.bench.values(driving));
                let folder = folders
                    .write_report("reglages", &[("reglages.toml", text.as_bytes())])
                    .map_err(|e| e.to_string())?;
                return Ok(format!("Réglages enregistrés dans {}", folder.display()));
            }
            // Handled before, since they need no race.
            Action::Open(_) | Action::Grid(_) | Action::ReloadTrack => {}
        }
        Ok(String::new())
    }
}

/// The values, with a note on those that differ from the ones of the game.
pub fn tuning_text(tuning: &Tuning) -> String {
    let usual = Tuning::default();
    values(tuning)
        .into_iter()
        .zip(KNOBS)
        .map(|((name, value), knob)| {
            let before = (knob.get)(&usual);
            if before == value {
                format!("{name} = {value:?}\n")
            } else {
                format!("{name} = {value:?} # {before:?}\n")
            }
        })
        .collect()
}
