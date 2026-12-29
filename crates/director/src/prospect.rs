//! What a shot is worth, from what it is going to show.

use std::collections::VecDeque;

use glam::Vec3;
use sim::{GridSize, KartId};
use track::{GRID_PLACES, Track};

use crate::interest::Each;
use crate::rules::*;
use crate::view::{Mount, Stand, View, heading, middle};
use crate::{Clear, Memory, Moment, Shot, Subjects};

/// The karts at one moment, and what happened to them since the one before.
struct Glimpse {
    places: [Vec3; GRID_PLACES],
    forward: [Vec3; GRID_PLACES],
    /// What each kart is worth for being there, with the others around it.
    presence: Each,
    actions: Each,
}

pub(crate) struct Prospects<'a> {
    glimpses: Vec<Glimpse>,
    /// Where cameras can stand for each kart.
    stands: Vec<(KartId, View)>,
    /// How much each kart and each look still count, from 0.0 to 1.0.
    fresh_karts: Each,
    fresh_looks: [f32; View::LOOKS],
    moments: &'a VecDeque<Moment>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Worth {
    pub(crate) total: f32,
    /// Moments until the kart leaves the picture, or something spoils it.
    lasts: usize,
}

impl Worth {
    /// The kart is not in the picture any more.
    pub(crate) fn is_lost(self) -> bool {
        self.lasts == 0
    }

    fn may_begin(self, more_than: f32) -> bool {
        self.lasts > LEAST_MOMENTS && self.total > more_than
    }
}

impl<'a> Prospects<'a> {
    pub(crate) fn of(moments: &'a VecDeque<Moment>, memory: &Memory) -> Self {
        let fresh = |tires: f32| move |seen: f32| (-seen / tires).exp();
        let glimpses: Vec<_> = (0..=MOMENTS)
            .map(|n| Glimpse::of(moments, 1 + n * STRIDE))
            .collect();
        Self {
            stands: stands(moments),
            glimpses,
            fresh_karts: memory.karts.map(fresh(KART_TIRES)),
            fresh_looks: memory.looks.map(fresh(LOOK_TIRES)),
            moments,
        }
    }

    pub(crate) fn worth(&self, view: View, kart: KartId, is_clear: &impl Clear) -> Worth {
        let mut presence = [0.0; GRID_PLACES];
        let mut actions = [0.0; GRID_PLACES];
        let mut lasts = 0;
        let mut last = None;
        for glimpse in &self.glimpses {
            let seen = glimpse.seen(view, kart, is_clear);
            let towards = glimpse.towards(view, kart);
            let place = glimpse.places[kart.index()];
            let is_spoiled = |(way, from): (Vec3, Vec3)| {
                way.angle_between(towards) > WHIP || from.distance(place) > LEAP
            };
            let before = last.replace((towards, place));
            if seen[kart.index()] == 0.0 || before.is_some_and(is_spoiled) {
                break;
            }
            lasts += 1;
            for other in 0..GRID_PLACES {
                presence[other] += seen[other] * glimpse.presence[other];
                actions[other] += seen[other] * glimpse.actions[other];
            }
        }
        let mut worths: [f32; GRID_PLACES] = std::array::from_fn(|other| {
            let presence = presence[other] / self.glimpses.len() as f32;
            (presence + actions[other].min(MOST_ACTION)) * self.fresh_karts[other]
        });
        let main = std::mem::take(&mut worths[kart.index()]);
        // The least of them is worth the least, so it is added first.
        worths.sort_by(f32::total_cmp);
        let others = worths.iter().fold(0.0, |sum, worth| (sum + worth) * SHARE);
        Worth {
            total: (main + others) * self.fresh_looks[view.look()],
            lasts,
        }
    }

    /// The worth of a shot that follows this kart, whom some subjects make more interesting.
    pub(crate) fn following(
        &self,
        view: View,
        kart: KartId,
        subjects: Subjects,
        is_clear: &impl Clear,
    ) -> Worth {
        let worth = self.worth(view, kart, is_clear);
        Worth {
            total: worth.total * subjects[kart.index()],
            ..worth
        }
    }

    pub(crate) fn seen(&self, view: View, kart: KartId, is_clear: &impl Clear) -> Each {
        self.glimpses[0].seen(view, kart, is_clear)
    }

    /// The shot worth the most, if it is worth more than this and may follow the last one.
    pub(crate) fn best(
        &self,
        last: Option<Shot>,
        subjects: Subjects,
        more_than: f32,
        is_clear: &impl Clear,
    ) -> Option<(View, KartId)> {
        let karts = self.moments[1].race.grid();
        let carried = karts
            .karts()
            .flat_map(|kart| Mount::ALL.map(|mount| (kart, View::Carried(mount))));
        let open = |_: Vec3, _: Vec3| true;
        let mut hopes: Vec<_> = carried
            .chain(self.stands.iter().copied())
            .filter(|(kart, _)| subjects[kart.index()] > 0.0)
            .filter(|(kart, view)| last.is_none_or(|last| self.may_follow(&last, *view, *kart)))
            .map(|(kart, view)| (self.following(view, kart, subjects, &open), view, kart))
            .filter(|(hope, ..)| hope.may_begin(more_than))
            .collect();
        hopes.sort_by(|(a, ..), (b, ..)| b.total.total_cmp(&a.total));

        // Walls only take away from what is hoped, so most shots need no closer look.
        let mut best = None;
        let mut bar = more_than;
        for (hope, view, kart) in hopes {
            if hope.total <= bar {
                break;
            }
            let worth = self.following(view, kart, subjects, is_clear);
            if worth.may_begin(bar) {
                best = Some((view, kart));
                bar = worth.total;
            }
        }
        best
    }

    fn may_follow(&self, last: &Shot, view: View, kart: KartId) -> bool {
        let now = &self.glimpses[0];
        let from = |view| now.towards(view, kart);
        kart != last.kart || from(view).angle_between(from(last.view)) >= LEAST_TURN.to_radians()
    }
}

/// Beside the road that each kart is going to take, sooner and later in the shot.
fn stands(moments: &VecDeque<Moment>) -> Vec<(KartId, View)> {
    /// In moments. By the last one, the kart only comes closer.
    const PASSED: [usize; 3] = [5, 10, MOMENTS];
    let track: &Track = moments[1].race.track();
    let mut stands = Vec::new();
    for at in PASSED {
        for (id, kart) in moments[1 + at * STRIDE].race.karts() {
            let road = track.at(kart.progress().spot());
            for stand in Stand::ALL {
                let views = stand
                    .places(&road)
                    .map(|place| View::Standing(stand, place));
                stands.extend(views.map(|view| (id, view)));
            }
        }
    }
    stands
}

impl Glimpse {
    fn of(moments: &VecDeque<Moment>, at: usize) -> Self {
        let race = &moments[at].race;
        // Out of sight, for the places of the grid that nobody takes.
        let mut places = [Vec3::INFINITY; GRID_PLACES];
        let mut forward = [Vec3::NEG_Z; GRID_PLACES];
        for (id, kart) in race.karts() {
            let body = kart.body();
            places[id.index()] = body.position;
            forward[id.index()] = heading(body.velocity, body.facing());
        }
        let nearest = |kart: usize| {
            let others = (0..race.grid().get()).filter(|other| *other != kart);
            others.fold(f32::INFINITY, |near, other| {
                near.min(places[other].distance(places[kart]))
            })
        };
        let mut actions = [0.0; GRID_PLACES];
        for moment in moments.range(at.saturating_sub(STRIDE - 1).max(2).min(at + 1)..=at) {
            for (sum, action) in actions.iter_mut().zip(moment.actions) {
                *sum += action;
            }
        }
        Self {
            presence: std::array::from_fn(|kart| PRESENCE + (-nearest(kart) / COMPANY).exp()),
            places,
            forward,
            actions,
        }
    }

    fn eye(&self, view: View, kart: KartId) -> Vec3 {
        view.eye(self.places[kart.index()], self.forward[kart.index()])
    }

    fn towards(&self, view: View, kart: KartId) -> Vec3 {
        let away = middle(self.places[kart.index()]) - self.eye(view, kart);
        away.normalize_or_zero()
    }

    /// How well each kart is seen, from 0.0 to 1.0. None is when one of them is on the camera.
    fn seen(&self, view: View, kart: KartId, is_clear: &impl Clear) -> Each {
        let eye = self.eye(view, kart);
        let middles = self.places.map(middle);
        let mut seen = [0.0; GRID_PLACES];
        if middles.iter().any(|middle| middle.distance(eye) < TOUCH) {
            return seen;
        }
        let way = self.towards(view, kart);
        let field = view.field(middles[kart.index()].distance(eye));
        for (id, middle) in GridSize::FULL.karts().zip(middles) {
            let away = middle.distance(eye);
            let is_in =
                id == kart || (middle - eye).normalize_or_zero().dot(way) > (0.5 * field).cos();
            // The camera behind a kart always sees it, wherever its player goes.
            let is_followed = id == kart && view == View::Carried(Mount::Behind);
            if away <= REACH && is_in && (is_followed || is_clear(middle, eye)) {
                seen[id.index()] = (NEAR / away).min(1.0);
            }
        }
        seen
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use sim::{Race, Tick};

    use super::*;
    use crate::ANYONE;
    use crate::tests::{at_rest, kart};

    const OPEN: fn(Vec3, Vec3) -> bool = |_, _| true;
    const WALLS: fn(Vec3, Vec3) -> bool = |_, _| false;

    /// Karts put this far from the start line in each tick.
    fn film<const N: usize>(places: impl Fn(usize) -> [f32; N]) -> VecDeque<Moment> {
        let race = at_rest(&places(0));
        let at = |n| {
            let mut race: Race = race.clone();
            for (kart, place) in race.grid().karts().zip(places(n)) {
                race.place(kart, place);
            }
            Moment {
                race,
                actions: [0.0; GRID_PLACES],
            }
        };
        (0..2 + MOMENTS * STRIDE).map(at).collect()
    }

    fn worth(moments: &VecDeque<Moment>, view: View, at: usize) -> Worth {
        Prospects::of(moments, &Memory::default()).worth(view, kart(at), &OPEN)
    }

    /// Beside the road, this far along it and from its middle.
    fn standing(moments: &VecDeque<Moment>, along: f32, aside: f32) -> View {
        let road = moments[0].race.track().at(along);
        View::Standing(Stand::Bank, road.across(aside) + Vec3::Y * 2.0)
    }

    const BEHIND: View = View::Carried(Mount::Behind);

    #[test]
    fn a_shot_is_worth_its_kart_then_less_and_less_of_the_others() {
        // Far enough from one another for company not to count.
        let moments = film(|_| [20.0, 60.0, 40.0]);
        let sky = View::Standing(
            Stand::Crane,
            moments[0].race.track().at(40.0).position + Vec3::Y * 30.0,
        );
        let glimpse = Glimpse::of(&moments, 1);
        let seen = glimpse.seen(sky, kart(2), &OPEN);
        let alone = seen[2] * glimpse.presence[2];
        assert!((worth(&moments, sky, 2).total - alone).abs() < 1e-5);

        let moments = film(|_| [20.0, 32.0, 26.0]);
        let glimpse = Glimpse::of(&moments, 1);
        let seen = glimpse.seen(BEHIND, kart(0), &OPEN);
        let mut parts = [0, 1, 2].map(|kart| seen[kart] * glimpse.presence[kart]);
        assert!(parts.iter().all(|part| *part > 0.0), "{parts:?}");
        let main = parts[0];
        parts[0] = 0.0;
        parts.sort_by(f32::total_cmp);
        let expected = main + SHARE * parts[2] + SHARE * SHARE * parts[1];
        assert!((worth(&moments, BEHIND, 0).total - expected).abs() < 1e-5);
    }

    #[test]
    fn what_is_going_to_happen_counts_up_to_a_limit() {
        let mut moments = film(|_| [20.0]);
        let quiet = worth(&moments, BEHIND, 0).total;
        let last = 1 + MOMENTS * STRIDE;
        // The first moment ends with tick 1, and the second one with tick 31.
        for (at, more) in [(1, 0.0), (2, 1.0), (1 + STRIDE, 2.0), (last, 3.0)] {
            moments[at].actions[0] = 1.0;
            let total = worth(&moments, BEHIND, 0).total;
            assert!((total - quiet - more).abs() < 1e-4, "{at}: {total}");
        }
        moments[50].actions[0] = 9.0;
        let total = worth(&moments, BEHIND, 0).total;
        assert!((total - quiet - MOST_ACTION).abs() < 1e-4);
    }

    #[test]
    fn what_was_seen_is_worth_less() {
        let moments = film(|_| [20.0]);
        let fresh = worth(&moments, BEHIND, 0).total;
        let mut karts = Memory::default();
        karts.karts[0] = KART_TIRES;
        let mut looks = Memory::default();
        looks.looks[BEHIND.look()] = LOOK_TIRES;
        for memory in [karts, looks] {
            let tired = Prospects::of(&moments, &memory).worth(BEHIND, kart(0), &OPEN);
            assert!((tired.total - fresh * (-1.0_f32).exp()).abs() < 1e-5);
        }
    }

    #[test]
    fn a_camera_sees_what_its_field_holds_and_nothing_stands_before() {
        let moments = film(|_| [20.0, 32.0, 100.0]);
        let glimpse = Glimpse::of(&moments, 1);
        let seen = |view, at, is_clear| glimpse.seen(view, kart(at), &is_clear)[..3].to_vec();
        let behind = seen(BEHIND, 0, OPEN);
        assert_eq!((behind[0], behind[2]), (1.0, 0.0));
        assert!((0.75..0.85).contains(&behind[1]), "{behind:?}");
        assert_eq!(seen(BEHIND, 1, OPEN)[0], 0.0, "it is behind the camera");
        assert_eq!(seen(BEHIND, 0, WALLS), [1.0, 0.0, 0.0]);
        let ahead = View::Carried(Mount::Ahead);
        assert_eq!(seen(ahead, 1, WALLS), [0.0; 3]);
        assert!(seen(ahead, 1, OPEN)[0] > 0.0, "it looks back");
        // 28 m away, then too far.
        assert!((seen(standing(&moments, 20.0, 28.0), 0, OPEN)[0] - 0.5).abs() < 0.02);
        assert_eq!(seen(standing(&moments, 20.0, 56.0), 0, OPEN)[0], 0.0);
        assert_eq!(seen(standing(&moments, 20.0, 1.0), 0, OPEN), [0.0; 3]);
    }

    #[test]
    fn a_shot_lasts_until_something_spoils_it() {
        let still = film(|_| [20.0]);
        assert_eq!(worth(&still, BEHIND, 0).lasts, MOMENTS + 1);
        // Put back on the road after two moments.
        let fallen = film(|n| [if n > 2 * STRIDE { 80.0 } else { 20.0 }]);
        assert_eq!(worth(&fallen, BEHIND, 0).lasts, 2);
        // At 24 m/s, close to the camera or far from it.
        let fast = film(|n| [20.0 + 0.2 * n as f32]);
        let near = worth(&fast, standing(&fast, 32.0, 6.0), 0);
        assert!((1..4).contains(&near.lasts), "{near:?}");
        let far = worth(&fast, standing(&fast, 60.0, 25.0), 0);
        assert_eq!(far.lasts, MOMENTS + 1);
        // It goes out of reach.
        let gone = worth(&fast, standing(&fast, -20.0, 8.0), 0);
        assert!((1..=MOMENTS).contains(&gone.lasts), "{gone:?}");
    }

    #[test]
    fn a_shot_that_would_end_too_soon_does_not_begin() {
        let still = film(|_| [20.0]);
        assert!(!worth(&still, BEHIND, 0).is_lost());
        assert!(worth(&still, standing(&still, 20.0, 56.0), 0).is_lost());
        let fallen = film(|n| [if n > 2 * STRIDE { 80.0 } else { 20.0 }]);
        let prospects = Prospects::of(&fallen, &Memory::default());
        assert_eq!(prospects.best(None, ANYONE, 0.0, &OPEN), None);
    }

    #[test]
    fn a_kart_is_worth_more_near_another() {
        let moments = film(|_| [20.0, 26.0, 100.0]);
        let glimpse = Glimpse::of(&moments, 1);
        let gap = glimpse.places[0].distance(glimpse.places[1]);
        let near = PRESENCE + (-gap / COMPANY).exp();
        assert!((glimpse.presence[0] - near).abs() < 1e-6);
        assert!((glimpse.presence[1] - near).abs() < 1e-6);
        assert!((glimpse.presence[2] - PRESENCE).abs() < 0.01);
    }

    #[test]
    fn cameras_stand_where_the_kart_is_going_to_be() {
        let moments = film(|n| [20.0 + 0.2 * n as f32]);
        let track = moments[0].race.track();
        let mut expected = Vec::new();
        for tick in [151, 301, 421] {
            let road = track.at(20.0 + 0.2 * tick as f32);
            expected.extend(Stand::ALL.iter().flat_map(|stand| stand.places(&road)));
        }
        let stands = stands(&moments);
        assert_eq!(stands.len(), expected.len());
        for ((id, view), place) in stands.into_iter().zip(expected) {
            assert_eq!(id, kart(0));
            assert!(view.eye(Vec3::ZERO, Vec3::X).distance(place) < 0.02);
        }
    }

    #[test]
    fn a_shot_spoiled_by_a_wall_gives_way_to_a_better_one() {
        let moments = film(|_| [20.0, 32.0, 26.0]);
        let prospects = Prospects::of(&moments, &Memory::default());
        let hidden = middle(prospects.glimpses[0].places[2]);
        let is_clear = |middle: Vec3, _: Vec3| middle.distance(hidden) > 0.1;
        let (view, at) = prospects.best(None, ANYONE, 0.0, &is_clear).unwrap();
        let most = prospects.worth(view, at, &is_clear).total;
        let hoped = prospects.best(None, ANYONE, 0.0, &OPEN).unwrap();
        assert_ne!(hoped, (view, at), "the wall changes nothing here");
        let karts = moments[0].race.grid().karts();
        let carried = karts.flat_map(|at| Mount::ALL.map(|mount| (at, View::Carried(mount))));
        for (at, view) in carried.chain(prospects.stands.iter().copied()) {
            let worth = prospects.worth(view, at, &is_clear);
            assert!(
                worth.total <= most || worth.lasts <= LEAST_MOMENTS,
                "{view:?}"
            );
        }
    }

    #[test]
    fn walls_decide_between_the_shots_that_are_hoped() {
        let moments = film(|_| [20.0, 60.0]);
        let prospects = Prospects::of(&moments, &Memory::default());
        let (view, _) = prospects.best(None, ANYONE, 0.0, &WALLS).unwrap();
        assert_eq!(view, BEHIND);
        let (view, kart) = prospects.best(None, ANYONE, 0.0, &OPEN).unwrap();
        let most = prospects.worth(view, kart, &OPEN).total;
        for mount in Mount::ALL.map(View::Carried) {
            assert!(prospects.worth(mount, kart, &OPEN).total <= most);
        }
        assert_eq!(prospects.best(None, ANYONE, most, &OPEN), None);
        assert!(prospects.best(None, ANYONE, 0.99 * most, &OPEN).is_some());
    }

    #[test]
    fn who_accelerates_by_hand_is_followed_unless_more_happens_to_another() {
        let mut moments = film(|_| [20.0, 100.0]);
        let followed = |moments: &VecDeque<Moment>, by_hand: usize| {
            let mut subjects = ANYONE;
            subjects[by_hand] = BY_HAND;
            let prospects = Prospects::of(moments, &Memory::default());
            let (_, at) = prospects.best(None, subjects, 0.0, &OPEN).unwrap();
            at.index()
        };
        assert_eq!([0, 1].map(|by_hand| followed(&moments, by_hand)), [0, 1]);
        moments[50].actions[0] = DRIFT;
        assert_eq!([0, 1].map(|by_hand| followed(&moments, by_hand)), [0, 0]);
    }

    #[test]
    fn a_cut_changes_the_kart_or_the_side() {
        let moments = film(|_| [20.0, 60.0]);
        let prospects = Prospects::of(&moments, &Memory::default());
        let above = View::Carried(Mount::Above);
        let left = View::Carried(Mount::Left);
        for (from, view, at, may) in [
            (BEHIND, BEHIND, 0, false),
            (BEHIND, BEHIND, 1, true),
            (BEHIND, standing(&moments, 14.0, 0.5), 0, false),
            (BEHIND, left, 0, true),
            (BEHIND, above, 0, true),
        ] {
            let last = Shot {
                view: from,
                kart: kart(0),
                since: Tick::default(),
            };
            let is_allowed = prospects.may_follow(&last, view, kart(at));
            assert_eq!(is_allowed, may, "{from:?}, then {view:?} of {at}");
        }
    }
}
