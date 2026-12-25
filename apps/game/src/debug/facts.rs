//! The state of one kart, in words.

use input::{Button, DriveInput, Pedal};
use serde::Serialize;
use sim::{Boost, Kart, KartId, Motion, Race, Side, TICKS_PER_SECOND};
use track::VERGE;
use track::Way;

use super::telemetry::slip;
use crate::race::Driving;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Fact {
    pub name: &'static str,
    pub value: String,
}

pub fn motion(kart: &Kart, race: &Race) -> String {
    match kart.motion() {
        Motion::OnGrid { pressed: None } => "sur la grille".into(),
        Motion::OnGrid { pressed: Some(at) } => format!(
            "sur la grille, dérapage tenu depuis {:.2} s",
            race.tick().seconds_since(at)
        ),
        Motion::Rolling => "roule".into(),
        Motion::Drifting { side, charge } => format!(
            "dérape à {} depuis {:.2} s, {}",
            match side {
                Side::Left => "gauche",
                Side::Right => "droite",
            },
            charge.seconds(),
            match charge.boost(race.tuning()) {
                None => "sans boost",
                Some(Boost::Small) => "petit boost",
                Some(Boost::Large) => "grand boost",
            }
        ),
        Motion::Airborne { left } => {
            format!("en l'air, a quitté la route à {:.1} m", left.distance)
        }
        Motion::Respawning { until } => {
            format!("revient dans {:.2} s", until.seconds_since(race.tick()))
        }
    }
}

/// Every fact about a kart. `input` is what its driver asks now, when it is known.
pub fn of(driving: &Driving, id: KartId, input: Option<DriveInput>) -> Vec<Fact> {
    let race = driving.race();
    let Some(kart) = race.kart(id) else {
        return Vec::new();
    };
    let (body, progress, track) = (kart.body(), kart.progress(), race.track());
    let place = track.place(body.position, progress.spot());
    let road = track.at(place.spot());
    let mut facts = Vec::new();
    let mut add = |name, value| facts.push(Fact { name, value });
    let [x, y, z] = body.position.to_array();
    add("Position", format!("{x:.2}  {y:.2}  {z:.2} m"));
    let facing = body.heading.to_degrees().rem_euclid(360.0);
    add("Cap", format!("{facing:.1}°"));
    add("Vitesse", format!("{:.2} m/s", body.speed()));
    let [x, y, z] = body.velocity.to_array();
    add("Vecteur vitesse", format!("{x:.2}  {y:.2}  {z:.2} m/s"));
    if let Some(before) = driving.previous().kart(id) {
        let change = (body.velocity - before.body().velocity) * TICKS_PER_SECOND as f32;
        add("Accélération", format!("{:.1} m/s²", change.length()));
    }
    add("Angle de glisse", format!("{:.1}°", slip(body)));
    add("État", motion(kart, race));
    add(
        "Boost restant",
        format!("{:.2} s", kart.boost_left(race.tick())),
    );
    add(
        "Tour et distance",
        format!(
            "{} · {:.1} / {:.1} m{}",
            progress.laps + 1,
            progress.distance,
            track.length(),
            match progress.way {
                Way::Lap => String::new(),
                Way::Fork(index) => format!(", fourche {}", index + 1),
            }
        ),
    );
    let edge = place.offset.abs() - road.half_width;
    let ground = ground(edge);
    add(
        "Écart au centre",
        format!("{:+.2} / {:.2} m, {ground}", place.offset, road.half_width),
    );
    add("Hauteur", format!("{:+.3} m", place.height));
    if let Some(input) = input {
        add("Commandes", asked(input));
        if let Some(forces) = race.forces(id, input) {
            add(
                "Forces",
                format!(
                    "moteur {:+.1}, adhérence {:+.1}, gravité {:+.1} m/s²",
                    forces.push, forces.grip, forces.gravity
                ),
            );
            add("Vitesse visée", format!("{:.1} m/s", forces.target));
        }
    }
    if let Some(time) = race.time_of(kart) {
        add("Arrivée", format!("{time:.3} s"));
    }
    facts
}

/// What is this far beyond the edge of the road.
fn ground(edge: f32) -> &'static str {
    if edge <= 0.0 {
        "route"
    } else if edge <= VERGE {
        "accotement"
    } else {
        "vide"
    }
}

/// What a driver asks for.
pub fn asked(input: DriveInput) -> String {
    let pedal = match input.pedal {
        Pedal::Coast => "roue libre",
        Pedal::Accelerate => "accélère",
        Pedal::Brake => "freine",
    };
    let drift = match input.drift {
        Button::Up => "",
        Button::Down => ", dérapage tenu",
    };
    format!("direction {:+.2}, {pedal}{drift}", input.steer.get())
}

#[cfg(test)]
mod tests {
    use input::Steer;
    use replay::{Setup, Timeline};
    use sim::{GridSize, Tuning};

    use super::*;

    fn value(facts: &[Fact], name: &str) -> String {
        let found = facts.iter().find(|f| f.name == name);
        found.map(|f| f.value.clone()).unwrap_or_default()
    }

    #[test]
    fn a_kart_is_described_as_it_drives() {
        let house = include_str!("../../../../tracks/house.toml");
        let setup = Setup::new(house, GridSize::new(1).unwrap(), Tuning::default()).unwrap();
        let mut driving = Driving::workshop(Timeline::new(setup));
        let id = driving.race().karts().next().unwrap().0;
        let mut drive = |ticks, input: DriveInput| {
            for _ in 0..ticks {
                driving.tinker(|t| t.drive(&[input], &[]));
            }
            of(&driving, id, Some(input))
        };
        let waiting = drive(
            60,
            DriveInput {
                drift: Button::Down,
                ..DriveInput::default()
            },
        );
        assert_eq!(
            value(&waiting, "État"),
            "sur la grille, dérapage tenu depuis 0.50 s"
        );
        assert_eq!(value(&waiting, "Forces"), "");
        assert_eq!(value(&waiting, "Accélération"), "0.0 m/s²");
        let going = drive(
            420,
            DriveInput {
                pedal: Pedal::Accelerate,
                steer: Steer::new(0.02),
                ..DriveInput::default()
            },
        );
        assert_eq!(value(&going, "État"), "roule");
        assert_eq!(value(&going, "Vitesse visée"), "25.0 m/s");
        assert!(value(&going, "Commandes").starts_with("direction +0.02, accélère"));
        assert!(value(&going, "Écart au centre").ends_with("route"));
        assert!(of(&driving, id, None).len() < going.len());
    }

    #[test]
    fn beyond_the_road_comes_the_verge_then_nothing() {
        let grounds = [-1.0, 0.1, VERGE + 0.1].map(ground);
        assert_eq!(grounds, ["route", "accotement", "vide"]);
    }

    #[test]
    fn acceleration_is_the_one_of_the_last_tick() {
        let house = include_str!("../../../../tracks/house.toml");
        let setup = Setup::new(house, GridSize::new(1).unwrap(), Tuning::default()).unwrap();
        let mut driving = Driving::workshop(Timeline::new(setup));
        let go = DriveInput {
            pedal: Pedal::Accelerate,
            ..DriveInput::default()
        };
        for _ in 0..480 {
            driving.tinker(|t| t.drive(&[go], &[]));
        }
        let speed = |race: &Race| race.karts().next().unwrap().1.body().speed();
        let gained = (speed(driving.race()) - speed(driving.previous())) * 120.0;
        let id = driving.race().karts().next().unwrap().0;
        let told = value(&of(&driving, id, None), "Accélération");
        let told: f32 = told.split(' ').next().unwrap().parse().unwrap();
        assert!(
            gained > 5.0 && (told - gained).abs() < 0.5,
            "{told} {gained}"
        );
    }
}
