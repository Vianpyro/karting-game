//! The draw of the next race: a light jumps over the votes, slows down and stops on one of them.

use std::time::Duration;

use authority::DRAW;
use bevy::prelude::*;
use protocol::room::Wait;
use sim::{Stance, TICKS_PER_SECOND};

use super::people::{People, badge};
use super::{Format, shown};
use crate::cardboard::{Kit, Workbench, whole};
use crate::choice::Offer;
use crate::settings::{Previews, Settings};
use crate::table::Table;
use crate::texts::LobbyTexts;

/// Until the light stops. The winner is then read until the race starts.
const JUMPS: Duration = Duration::from_millis(2000);
/// The light jumps at least this many times.
const LEAST: usize = 14;
/// Of the badge that is lit.
const GROWN: f32 = 1.45;

/// What the light can stop on, each with the same odds.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
#[require(Visibility)]
pub(super) enum Chance {
    /// By the number of the player.
    Vote(usize),
    /// By its place, when nobody has voted.
    Cup(usize),
}

#[derive(Debug, Default, PartialEq, Resource)]
pub(super) enum Draw {
    #[default]
    Waiting,
    Jumping {
        since: Duration,
        path: Path,
    },
    Stopped(Chance),
}

/// Where the light goes, one after the other.
#[derive(Debug, PartialEq)]
pub(super) struct Path {
    jumps: Vec<Chance>,
    winner: Chance,
}

impl Path {
    /// Goes around all of them until it can stop on the winner.
    fn new(chances: &[Chance], winner: Chance) -> Self {
        let last = chances.iter().position(|chance| *chance == winner);
        let jumps = last.map_or(0, |last| LEAST.next_multiple_of(chances.len()) + last);
        Self {
            jumps: chances.iter().copied().cycle().take(jumps).collect(),
            winner,
        }
    }

    fn at(&self, age: Duration) -> Chance {
        let left = 1.0 - age.div_duration_f32(JUMPS).min(1.0);
        let done = (1.0 - left * left) * self.jumps.len() as f32;
        self.jumps
            .get(done as usize)
            .copied()
            .unwrap_or(self.winner)
    }
}

impl Draw {
    fn begin(chances: &[Chance], winner: Chance, previews: Previews, since: Duration) -> Self {
        match previews {
            Previews::Still => Self::Stopped(winner),
            Previews::Moving => Self::Jumping {
                since,
                path: Path::new(chances, winner),
            },
        }
    }

    pub(super) fn is_jumping(&self) -> bool {
        matches!(self, Self::Jumping { .. })
    }

    fn lit(&self, now: Duration) -> Option<Chance> {
        match self {
            Self::Waiting => None,
            Self::Jumping { since, path } => Some(path.at(now.saturating_sub(*since))),
            Self::Stopped(winner) => Some(*winner),
        }
    }
}

/// In the order of the band.
fn chances(stances: &[(usize, Stance)], offer: &Offer) -> Vec<Chance> {
    let voters = offer.cups().flat_map(|cup| {
        let voters = stances
            .iter()
            .filter(|(_, stance)| stance.vote() == Some(&cup.id));
        voters.map(|(number, _)| Chance::Vote(*number))
    });
    voters.collect()
}

pub(super) fn follow(
    table: Res<Table>,
    people: People,
    offer: Res<Offer>,
    (settings, time): (Res<Settings>, Res<Time<Real>>),
    mut draw: ResMut<Draw>,
) {
    let now = time.elapsed();
    let wait = table.view().map(|view| view.wait);
    let Some(Wait::Drawing { seconds, vote }) = wait else {
        draw.set_if_neq(Draw::Waiting);
        return;
    };
    match &*draw {
        Draw::Waiting => {
            let (chances, winner) = match vote {
                Some(number) => {
                    let winner = Chance::Vote(number.into());
                    (chances(&people.stances(), &offer), winner)
                }
                None => {
                    let cups = offer.cups().enumerate();
                    let cups: Vec<_> = cups.map(|(at, cup)| (Chance::Cup(at), &cup.id)).collect();
                    let won = cups.iter().find(|(_, id)| *id == table.cup());
                    let Some((winner, _)) = won else { return };
                    (cups.iter().map(|(chance, _)| *chance).collect(), *winner)
                }
            };
            // A station may hear of it late.
            let late = Duration::from_secs(
                (DRAW / TICKS_PER_SECOND)
                    .saturating_sub(seconds.into())
                    .into(),
            );
            *draw = Draw::begin(
                &chances,
                winner,
                settings.previews,
                now.saturating_sub(late),
            );
        }
        Draw::Jumping { since, path } if now.saturating_sub(*since) >= JUMPS => {
            *draw = Draw::Stopped(path.winner);
        }
        Draw::Jumping { .. } | Draw::Stopped(_) => {}
    }
}

pub(super) fn forget(mut draw: ResMut<Draw>) {
    *draw = Draw::Waiting;
}

/// A badge grows. The light on a cup is a frame of its own.
pub(super) fn light(
    draw: Res<Draw>,
    (settings, time): (Res<Settings>, Res<Time<Real>>),
    mut chances: Query<(
        &Chance,
        &mut Visibility,
        &mut UiTransform,
        &mut BorderColor,
        &mut ZIndex,
    )>,
) {
    let palette = settings.theme().palette();
    let lit = draw.lit(time.elapsed());
    for (chance, mut visibility, mut place, mut border, mut order) in &mut chances {
        let is_lit = lit == Some(*chance);
        match chance {
            Chance::Vote(_) => {
                let (scale, color) = if is_lit {
                    (GROWN, palette.mark)
                } else {
                    (1.0, palette.paper)
                };
                place.set_if_neq(UiTransform::from_scale(Vec2::splat(scale)));
                border.set_if_neq(BorderColor::all(color));
                order.set_if_neq(ZIndex(is_lit.into()));
            }
            Chance::Cup(_) => _ = visibility.set_if_neq(shown(is_lit)),
        }
    }
}

/// Tells what the light stopped on, at the bottom of the first tile.
#[derive(Component, Default)]
pub(super) struct Verdict(Option<Chance>);

pub(super) fn spawn(hole: &mut ChildSpawnerCommands) {
    let place = Node {
        top: auto(),
        bottom: vmin(0.8),
        flex_wrap: FlexWrap::Wrap,
        column_gap: vmin(1.4),
        row_gap: vmin(1.6),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        ..whole()
    };
    hole.spawn((Verdict::default(), place, ZIndex(1)));
}

pub(super) fn tell(
    mut commands: Commands,
    draw: Res<Draw>,
    offer: Res<Offer>,
    format: Res<Format>,
    bench: Workbench,
    mut verdicts: Query<(Entity, &mut Verdict)>,
) {
    let now = match &*draw {
        Draw::Stopped(winner) => Some(*winner),
        Draw::Waiting | Draw::Jumping { .. } => None,
    };
    for (id, mut verdict) in &mut verdicts {
        if verdict.0 == now {
            continue;
        }
        verdict.0 = now;
        let mut place = commands.entity(id);
        place.despawn_children();
        if let Some(winner) = now {
            let kit = bench.kit();
            let language = bench.settings.language();
            let cup = language.of(&offer.cup().name);
            let texts = &language.texts().lobby;
            place.with_children(|place| words(&kit, place, *format, cup, winner, texts));
        }
    }
}

fn words(
    kit: &Kit,
    place: &mut ChildSpawnerCommands,
    format: Format,
    cup: &str,
    winner: Chance,
    texts: &LobbyTexts,
) {
    let size = match format {
        Format::Wide => 4.0,
        Format::Square | Format::Tall => 2.6,
    };
    kit.sticker(place, &format!("{cup},"), size, ());
    match winner {
        Chance::Vote(number) => {
            let vote = Node {
                align_items: AlignItems::Center,
                column_gap: vmin(0.9),
                ..default()
            };
            place.spawn(vote).with_children(|vote| {
                kit.sticker(vote, texts.vote_of, size, ());
                badge(kit, vote, Some(number), 1.4 * size);
            });
        }
        Chance::Cup(_) => kit.sticker(place, texts.at_random, size, ()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VOTES: [Chance; 3] = [Chance::Vote(4), Chance::Vote(0), Chance::Vote(7)];

    fn seen(chances: &[Chance], winner: Chance) -> Vec<(Chance, u64)> {
        let path = Path::new(chances, winner);
        let mut seen: Vec<(Chance, u64)> = Vec::new();
        for millis in 0..=JUMPS.as_millis() as u64 {
            let at = path.at(Duration::from_millis(millis));
            if seen.last().is_none_or(|(last, _)| *last != at) {
                seen.push((at, millis));
            }
        }
        seen
    }

    #[test]
    fn the_light_goes_over_each_vote_and_slows_down_to_the_drawn_one() {
        for winner in VOTES {
            let seen = seen(&VOTES, winner);
            assert_eq!(seen.last().map(|(last, _)| *last), Some(winner));
            for turn in seen.windows(VOTES.len()) {
                let has = |vote| turn.iter().any(|(seen, _)| *seen == vote);
                assert!(VOTES.into_iter().all(has), "{turn:?}");
            }
            let times: Vec<_> = seen.windows(2).map(|two| two[1].1 - two[0].1).collect();
            assert!(times.is_sorted_by(|a, b| *a <= b + 1), "{times:?}");
            assert!(times.last() > Some(&(5 * times[0])), "{times:?}");
        }
    }

    #[test]
    fn a_vote_alone_or_unknown_is_lit_at_once() {
        let own = Chance::Vote(3);
        assert_eq!(seen(&[own], own), [(own, 0)]);
        assert_eq!(seen(&VOTES, own), [(own, 0)]);
        assert_eq!(seen(&[], own), [(own, 0)]);
    }

    #[test]
    fn nothing_jumps_when_nothing_may_move() {
        let draw = |previews| Draw::begin(&VOTES, VOTES[1], previews, Duration::ZERO);
        assert_eq!(draw(Previews::Still), Draw::Stopped(VOTES[1]));
        assert!(draw(Previews::Moving).is_jumping());
    }
}
