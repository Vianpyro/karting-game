//! The speed of each kart, on the cards of the board behind its driver.

use bevy::prelude::*;
use track::GRID_PLACES;

use super::toys::Toy;
use super::{Model, shown_if};
use crate::on_screen::OnScreen;

/// Between two cards, for a digit of size one.
const APART: f32 = 0.23 / 0.24;
/// The hundreds, the tens and the units.
const CARDS: [Card; 3] = [Card(100), Card(10), Card(1)];

/// Every digit in the light of each place.
#[derive(Resource)]
pub(crate) struct Digits([[Handle<Mesh>; 10]; GRID_PLACES]);

impl Digits {
    pub(super) fn shapes(toy: impl Fn(usize) -> Toy) -> [[Mesh; 10]; GRID_PLACES] {
        std::array::from_fn(|place| std::array::from_fn(|digit| toy(place).digit(digit)))
    }

    pub(super) fn new(
        shapes: [[Mesh; 10]; GRID_PLACES],
        mut keep: impl FnMut(Mesh) -> Handle<Mesh>,
    ) -> Self {
        Self(shapes.map(|digits| digits.map(&mut keep)))
    }

    /// The cards of a kart that stands still.
    pub(super) fn cards(
        &self,
        place: usize,
        board: Transform,
    ) -> impl Iterator<Item = (Card, Mesh3d, Visibility, Transform)> {
        CARDS.into_iter().zip(-1_i8..).map(move |(card, column)| {
            let digit = card.digit(0);
            (
                card,
                Mesh3d(self.0[place][digit.unwrap_or(0)].clone()),
                shown_if(digit.is_some()),
                board * Transform::from_xyz(f32::from(column) * APART, 0.0, 0.0),
            )
        })
    }
}

/// What a digit counts, in km/h.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct Card(usize);

impl Card {
    /// Nothing in front of the first digit.
    fn digit(self, speed: usize) -> Option<usize> {
        (speed >= self.0 || self.0 == 1).then_some(speed / self.0 % 10)
    }
}

/// In whole km/h, backwards too, up to what three cards can tell.
fn kilometres_per_hour(speed: f32) -> usize {
    (speed.abs() * 3.6).round().min(999.0) as usize
}

pub(crate) fn turn_cards(
    on_screen: OnScreen,
    digits: Res<Digits>,
    models: Query<(&Model, &Children)>,
    mut cards: Query<(&Card, &mut Mesh3d, &mut Visibility)>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let race = seen.race();
    for (id, kart) in race.karts() {
        let speed = kilometres_per_hour(kart.body().speed());
        let place = id.index();
        let models = models
            .iter()
            .filter(|(model, _)| model.place == place && model.is_in(race));
        for (_, parts) in models {
            let mut cards = cards.iter_many_mut(parts);
            while let Some(card) = cards.fetch_next() {
                let Ok((card, mut shape, mut shown)) = card else {
                    continue;
                };
                let digit = card.digit(speed);
                shown.set_if_neq(shown_if(digit.is_some()));
                if let Some(digit) = digit {
                    shape.set_if_neq(Mesh3d(digits.0[place][digit].clone()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(speed: f32) -> String {
        let speed = kilometres_per_hour(speed);
        let digits = CARDS.iter().filter_map(|card| card.digit(speed));
        digits.map(|digit| digit.to_string()).collect()
    }

    #[test]
    fn the_cards_tell_the_speed_without_useless_zeros() {
        assert_eq!(read(0.0), "0");
        assert_eq!(read(-2.5), "9");
        assert_eq!(read(25.0), "90");
        assert_eq!(read(30.0), "108");
        assert_eq!(read(1000.0), "999");
    }
}
