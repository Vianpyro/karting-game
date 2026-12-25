//! Phones as controllers. Absent when no server is configured.

use bevy::prelude::*;
use net::station;

use crate::Screen;
use crate::players::LocalPlayers;
use crate::table::Table;

#[derive(Resource)]
pub struct Phones(pub station::Phones);

pub fn plugin(app: &mut App) {
    app.init_resource::<LocalPlayers>().add_systems(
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

fn show_seats(phones: Res<Phones>, players: Res<LocalPlayers>, table: Option<Res<Table>>) {
    let places = table.map_or(0..0, |table| table.places());
    for phone in phones.0.connected() {
        phones.0.seat(phone, players.seat(phone, places.clone()));
    }
}
