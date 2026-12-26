//! Rays that look for what the scenery does to a sound, on a thread of their own.

use std::io;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use glam::Vec3;

use crate::mixer::KARTS;
use crate::space::{Space, Wall};

/// Metres per second.
const SOUND: f32 = 343.0;
const RAYS: usize = 96;
const BOUNCES: usize = 3;
/// Echoes from further away are too faint, in metres.
const FAR: f32 = 50.0;
/// The longest an echo takes, in seconds.
pub(crate) const LATEST: f32 = 2.0 * FAR / SOUND;

/// A player who hears the race.
#[derive(Clone, Copy, Debug)]
pub struct Listener {
    pub at: Vec3,
    /// Towards their right.
    pub right: Vec3,
}

/// Where everyone is now.
#[derive(Clone, Debug)]
pub struct Whereabouts {
    pub listeners: Vec<Listener>,
    /// Karts that a wall may hide, each with the listener who hears it.
    pub karts: [Option<(usize, Vec3)>; KARTS],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Echo {
    /// In seconds.
    pub delay: f32,
    /// From 0 to 1.
    pub level: f32,
}

/// What surrounds a listener.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surroundings {
    /// From the left, then from the right.
    pub echoes: [Echo; 2],
    /// From 0, a field, to 1, a sealed room.
    pub closed: f32,
}

/// What the scenery does to the race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acoustics {
    pub views: [Surroundings; KARTS],
    /// How much of each kart gets through, from 0 to 1.
    pub through: [f32; KARTS],
}

impl Acoustics {
    /// Without any scenery.
    pub const OPEN: Self = Self {
        views: [Surroundings {
            echoes: [Echo {
                delay: 0.05,
                level: 0.0,
            }; 2],
            closed: 0.0,
        }; KARTS],
        through: [1.0; KARTS],
    };

    pub fn of(space: &Space, now: &Whereabouts) -> Self {
        let mut found = Self::OPEN;
        for (view, listener) in found.views.iter_mut().zip(&now.listeners) {
            *view = surroundings(space, listener);
        }
        for (through, kart) in found.through.iter_mut().zip(now.karts) {
            if let Some((view, at)) = kart
                && let Some(listener) = now.listeners.get(view)
            {
                *through = getting_through(space, listener.at, at);
            }
        }
        found
    }
}

fn surroundings(space: &Space, listener: &Listener) -> Surroundings {
    let mut returned = 0;
    let mut sides = [(0.0, 0.0); 2];
    for mut way in sphere() {
        let mut at = listener.at;
        for bounce in 0..BOUNCES {
            let Some(hit) = space.hit(at, way, FAR) else {
                break;
            };
            // Just before the surface, or the next ray would start behind it.
            at += way * hit.away + hit.face * 0.01;
            // The ground is always there, and gives no echo that one would notice.
            if bounce == 0 && hit.face.y < 0.5 {
                let across = way.dot(listener.right);
                let share = across.abs() / (1.0 + hit.away / 4.0);
                let side = &mut sides[usize::from(across > 0.0)];
                side.0 += hit.away * share;
                side.1 += share;
            } else if bounce > 0 && space.is_clear(at, listener.at) {
                returned += 1;
            }
            way = way.reflect(hit.face);
        }
    }
    let echo = |(away, share): (f32, f32)| Echo {
        delay: 2.0 * away / share.max(1e-6) / SOUND,
        level: (6.0 * share / RAYS as f32).min(0.8),
    };
    Surroundings {
        echoes: sides.map(echo),
        closed: returned as f32 / (RAYS * (BOUNCES - 1)) as f32,
    }
}

/// Ways spread evenly around a point.
fn sphere() -> impl Iterator<Item = Vec3> {
    const GOLDEN: f32 = 2.399_963;
    (0..RAYS).map(|n| {
        let y = 1.0 - 2.0 * (n as f32 + 0.5) / RAYS as f32;
        let (sin, cos) = (n as f32 * GOLDEN).sin_cos();
        let round = (1.0 - y * y).sqrt();
        Vec3::new(round * cos, y, round * sin)
    })
}

/// Through the matter, and around it by the shortest way that is clear.
fn getting_through(space: &Space, ear: Vec3, kart: Vec3) -> f32 {
    /// Metres of matter that leave a third.
    const MATTER: f32 = 0.4;
    /// Metres of detour that leave a third.
    const DETOUR: f32 = 5.0;
    const TURNS: usize = 8;
    let Some(Wall { matter, ends }) = space.wall(ear, kart) else {
        return 1.0;
    };
    let straight = ear.distance(kart);
    let (right, up) = (kart - ear).normalize_or(Vec3::Z).any_orthonormal_pair();
    // Along both faces of the wall, since a thick one has two corners to go around.
    let ways = [1.0, 2.0, 4.0, 7.0].into_iter().flat_map(|away| {
        (0..TURNS).map(move |turn| {
            let (sin, cos) = (turn as f32 * std::f32::consts::TAU / TURNS as f32).sin_cos();
            let aside = (right * cos + up * sin) * away;
            [ear, ends[0] + aside, ends[1] + aside, kart]
        })
    });
    let around = ways
        .filter(|way| way.windows(2).all(|leg| space.is_clear(leg[0], leg[1])))
        .map(|way| {
            let legs = way.windows(2).map(|leg| leg[0].distance(leg[1]));
            legs.sum::<f32>() - straight
        })
        .min_by(f32::total_cmp)
        .map_or(0.0, |detour| (-detour / DETOUR).exp());
    let across = (-matter / MATTER).exp();
    1.0 - (1.0 - around) * (1.0 - across)
}

/// Traces rays as long as it lives.
pub struct Tracer(SyncSender<Whereabouts>);

impl Tracer {
    /// The answers come out of the receiver.
    pub fn start(space: Space) -> io::Result<(Self, Receiver<Acoustics>)> {
        let (ask, asked) = sync_channel::<Whereabouts>(1);
        let (answer, answers) = sync_channel(4);
        thread::Builder::new().name("rays".into()).spawn(move || {
            for now in asked {
                // Lost when nobody plays the sound, and the next one replaces it anyway.
                let _ = answer.try_send(Acoustics::of(&space, &now));
            }
        })?;
        Ok((Self(ask), answers))
    }

    /// Not heard while the rays are late, so that nothing ever waits for them.
    pub fn ask(&self, now: Whereabouts) {
        let _ = self.0.try_send(now);
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    use std::time::Duration;

    use glam::Quat;

    use super::*;
    use crate::space::Solid;

    fn solid(centre: [f32; 3], half: [f32; 3]) -> Solid {
        Solid {
            centre: centre.into(),
            half: half.into(),
            turn: Quat::IDENTITY,
        }
    }

    /// What the tuned values give. Changing them has to be on purpose.
    fn is_near(found: f32, judged: f32) -> bool {
        (found / judged - 1.0).abs() < 0.02
    }

    fn floor() -> Solid {
        solid([0.0, -1.5, 0.0], [500.0, 0.5, 500.0])
    }

    fn at(solids: Vec<Solid>) -> Surroundings {
        let listener = Listener {
            at: Vec3::ZERO,
            right: Vec3::X,
        };
        surroundings(&Space::new(solids), &listener)
    }

    #[test]
    fn rays_leave_evenly_in_every_direction() {
        let ways: Vec<_> = sphere().collect();
        assert!(ways.iter().all(|way| (way.length() - 1.0).abs() < 1e-5));
        let mean = ways.iter().sum::<Vec3>() / RAYS as f32;
        assert!(mean.length() < 0.01, "{mean}");
        for way in &ways {
            let others = ways.iter().filter(|other| *other != way);
            let nearest = others
                .map(|other| way.angle_between(*other))
                .fold(9.0, f32::min);
            assert!((0.28..0.42).contains(&nearest), "{nearest}");
        }
    }

    #[test]
    fn a_covered_road_sends_more_back_than_an_open_one() {
        let open = at(vec![floor()]);
        assert_eq!(open.closed, 0.0);
        assert_eq!(open.echoes.map(|echo| echo.level), [0.0; 2]);
        let walls = [-6.0, 6.0].map(|x| solid([x, 1.0, 0.0], [0.5, 4.0, 40.0]));
        let street = at([vec![floor()], walls.to_vec()].concat());
        let roof = solid([0.0, 5.0, 0.0], [6.0, 0.5, 40.0]);
        let tunnel = at([vec![floor(), roof], walls.to_vec()].concat());
        assert!(is_near(street.closed, 0.26), "{street:?}");
        assert!(is_near(tunnel.closed, 0.953), "{tunnel:?}");
    }

    #[test]
    fn an_echo_comes_from_the_side_of_the_wall_and_later_from_further() {
        let wall = |x: f32| at(vec![floor(), solid([x, 5.0, 0.0], [0.5, 9.0, 30.0])]).echoes;
        let [left, right] = wall(5.5);
        assert_eq!(left.level, 0.0);
        assert!(is_near(right.level, 0.314), "{right:?}");
        // At least there and back, at most by a slanted way.
        assert!((10.0 / SOUND..20.0 / SOUND).contains(&right.delay));
        assert!(is_near(right.delay, 0.041), "{right:?}");
        assert_eq!(wall(-5.5)[1].level, 0.0);
        let further = wall(20.5)[1];
        assert!(further.level < 0.7 * right.level);
        assert!(further.delay > 2.0 * right.delay && further.delay < LATEST);
    }

    #[test]
    fn a_wall_hides_a_kart_as_much_as_it_is_thick_and_an_open_door_does_not() {
        let through = |solids| {
            let space = Space::new(solids);
            // Not along an axis from the middle of the world, which would hide a wrong way.
            let aside = Vec3::new(3.0, 1.0, 0.0);
            getting_through(&space, aside, aside + Vec3::Z * 10.0)
        };
        let wall = |thick: f32| vec![solid([0.0, 0.0, 5.0], [50.0, 50.0, thick / 2.0])];
        let (thin, thick) = (through(wall(0.1)), through(wall(2.0)));
        assert_eq!(through(vec![]), 1.0);
        assert!((thin - (-0.25_f32).exp()).abs() < 1e-3, "{thin}");
        assert!(thick < 0.01, "{thick}");
        // Two metres wide, straight ahead, then beside the line.
        let door = |x: f32| {
            let part = |from: f32, to: f32| {
                let half = (to - from) / 2.0;
                solid([3.0 + from + half, 0.0, 5.0], [half, 50.0, 1.0])
            };
            through(vec![part(-50.0, x - 1.0), part(x + 1.0, 50.0)])
        };
        assert_eq!(door(0.0), 1.0);
        let (near, far) = (door(2.0), door(7.0));
        assert!(is_near(near, 0.829) && is_near(far, 0.202), "{near} {far}");
    }

    #[test]
    fn a_hole_is_found_on_any_side_of_the_line() {
        let ear = Vec3::new(3.0, 1.0, 2.0);
        for facing in [0.0, 1.0].map(|quarter| Quat::from_rotation_y(quarter * FRAC_PI_2)) {
            for side in 0..8 {
                let (y, x) = (side as f32 * FRAC_PI_4).sin_cos();
                let hole = Vec3::new(4.0 * x, 4.0 * y, 0.0);
                // Four walls around a hole of 1.2 m.
                let walls = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y].map(|way| {
                    let wide = if way.x == 0.0 { 0.6 } else { 40.0 };
                    let half = way.abs() * 20.0 + (Vec3::ONE - way.abs()) * wide;
                    Solid {
                        centre: ear + facing * (hole + way * 20.6 + Vec3::Z * 5.0),
                        half: half.with_z(0.5),
                        turn: facing,
                    }
                });
                let kart = ear + facing * (Vec3::Z * 10.0);
                let through = getting_through(&Space::new(walls.into()), ear, kart);
                assert!(is_near(through, 0.582), "side {side}: {through}");
            }
        }
    }

    #[test]
    fn each_kart_is_heard_by_its_own_listener() {
        let space = Space::new(vec![solid([0.0, 0.0, 5.0], [90.0, 90.0, 1.0])]);
        let listener = |z| Listener {
            at: Vec3::Z * z,
            right: Vec3::X,
        };
        let mut karts = [None; KARTS];
        karts[2] = Some((0, Vec3::Z * 10.0));
        karts[3] = Some((1, Vec3::Z * 10.0));
        let now = Whereabouts {
            listeners: vec![listener(0.0), listener(20.0)],
            karts,
        };
        let found = Acoustics::of(&space, &now);
        assert!(found.through[2] < 0.05, "{:?}", found.through);
        assert_eq!(found.through[3], 1.0);
        assert_eq!(found.through[0], 1.0);
        assert_eq!(found.views[2], Acoustics::OPEN.views[2]);
        assert!(found.views[0].closed == 0.0);
    }

    #[test]
    fn the_thread_answers_and_ends_with_its_owner() {
        let (tracer, answers) = Tracer::start(Space::default()).unwrap();
        tracer.ask(Whereabouts {
            listeners: Vec::new(),
            karts: [None; KARTS],
        });
        let wait = Duration::from_secs(10);
        assert_eq!(answers.recv_timeout(wait), Ok(Acoustics::OPEN));
        drop(tracer);
        assert!(answers.recv().is_err());
    }
}
