//! Phones as controllers. Absent when no server is configured.

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;
use net::station;
use protocol::pairing::{Line, Standings};

use crate::Screen;
use crate::players::{LocalPlayers, color};
use crate::race::Driving;
use crate::table::Table;
use crate::views::{Sight, View};

#[derive(Resource)]
pub struct Phones(pub station::Phones);

pub fn plugin(app: &mut App) {
    app.init_resource::<LocalPlayers>().add_systems(
        Update,
        // Two karts side by side may change places at every tick.
        tell_standings
            .run_if(resource_exists::<Phones>)
            .run_if(on_timer(Duration::from_millis(100))),
    );
    app.add_systems(
        Update,
        (join_and_leave.run_if(in_state(Screen::Lobby)), show_seats)
            .chain()
            .run_if(resource_exists::<Phones>),
    );
}

fn join_and_leave(phones: Res<Phones>, mut players: ResMut<LocalPlayers>) {
    let connected = phones.0.connected();
    let mut now = players.clone();
    now.follow_phones(&connected);
    players.set_if_neq(now);
}

fn show_seats(
    phones: Res<Phones>,
    players: Res<LocalPlayers>,
    table: Option<Res<Table>>,
    screen: Res<State<Screen>>,
    views: Query<&View>,
) {
    let places = table.map_or(0..0, |table| table.places());
    let may_say = |player| {
        let mut views = views.iter();
        *screen.get() == Screen::Lobby
            || views.any(|view| view.rank == player && view.sight != Sight::Own)
    };
    for phone in phones.0.connected() {
        let seat = players.seat(phone, places.clone(), may_say);
        phones.0.seat(phone, seat);
    }
}

fn tell_standings(phones: Res<Phones>, driving: Option<Res<Driving>>) {
    let race = driving.as_ref().map(|driving| driving.race());
    let lines = race.into_iter().flat_map(|race| {
        race.ranking().into_iter().map(|id| Line {
            number: id.index() as u8 + 1,
            color: color(id.index()),
            time: race
                .kart(id)
                .and_then(|kart| race.time_of(kart))
                .map(hundredths),
        })
    });
    phones.0.tell(Standings {
        lines: lines.collect(),
    });
}

/// Cut as on the screen, so that a player never reads two times.
fn hundredths(seconds: f32) -> u32 {
    (seconds * 100.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_are_told_the_time_of_the_screen() {
        assert_eq!(hundredths(83.456), 8_345);
        assert_eq!(hundredths(5.0), 500);
    }
}
