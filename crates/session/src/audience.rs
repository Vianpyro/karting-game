use sim::GridSize;

use crate::rotation::{NextPlayers, Rotation, rotate};
use crate::{Presence, Refusal, StationId};

/// Of a room, whether they race or wait.
pub const MAX_VIEWERS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doors {
    Open,
    /// Those who are here stay.
    Closed,
}

#[derive(Debug)]
struct Viewer {
    station: StationId,
    presence: Presence,
}

#[derive(Debug)]
struct Seated {
    viewer: Viewer,
    /// Since they were called.
    races: u32,
}

/// The viewers of a room. Each has one place at most.
#[derive(Debug)]
pub(crate) struct Audience {
    owner: StationId,
    /// How many people may race, friends included.
    places: GridSize,
    doors: Doors,
    /// In the order they were called.
    seated: Vec<Seated>,
    /// The next one first.
    waiting: Vec<Viewer>,
}

impl Audience {
    pub(crate) fn new(owner: StationId) -> Self {
        Self {
            owner,
            places: GridSize::FULL,
            doors: Doors::Open,
            seated: Vec::new(),
            waiting: Vec::new(),
        }
    }

    pub(crate) fn owner(&self) -> StationId {
        self.owner
    }

    pub(crate) fn open(&mut self) {
        self.doors = Doors::Open;
    }

    pub(crate) fn close(&mut self) {
        self.doors = Doors::Closed;
    }

    pub(crate) fn open_places(&mut self, places: GridSize) {
        self.places = places;
    }

    pub(crate) fn join(&mut self, station: StationId) -> Result<(), Refusal> {
        match self.doors {
            Doors::Closed => Err(Refusal::NoQueue),
            Doors::Open if self.viewers().count() >= MAX_VIEWERS => Err(Refusal::QueueFull),
            Doors::Open => {
                self.push(station);
                Ok(())
            }
        }
    }

    fn push(&mut self, station: StationId) {
        self.waiting.push(Viewer {
            station,
            presence: Presence::Here,
        });
    }

    pub(crate) fn remove(&mut self, station: StationId) {
        self.seated.retain(|s| s.viewer.station != station);
        self.waiting.retain(|v| v.station != station);
    }

    pub(crate) fn has(&self, station: StationId) -> bool {
        self.viewers().any(|v| v.station == station)
    }

    /// Whether the station is a viewer.
    pub(crate) fn mark(&mut self, station: StationId, presence: Presence) -> bool {
        let seated = self.seated.iter_mut().map(|s| &mut s.viewer);
        let mut viewers = seated.chain(&mut self.waiting);
        let viewer = viewers.find(|v| v.station == station);
        viewer.map(|v| v.presence = presence).is_some()
    }

    /// Those who had a place and are away lose it. Those who wait keep their turn.
    pub(crate) fn forget_away(&mut self) {
        self.seated.retain(|s| s.viewer.is_here());
    }

    pub(crate) fn seated(&self) -> impl Iterator<Item = StationId> {
        let here = self.seated.iter().filter(|s| s.viewer.is_here());
        here.map(|s| s.viewer.station)
    }

    /// Without those who are away, who cannot be called.
    pub(crate) fn waiting(&self) -> impl Iterator<Item = StationId> {
        let here = self.waiting.iter().filter(|v| v.is_here());
        here.map(|v| v.station)
    }

    /// Who races next, beside this many friends. The race under way counts as finished for those
    /// who are `racing`.
    pub(crate) fn next(
        &self,
        friends: usize,
        next: NextPlayers,
        racing: impl Fn(StationId) -> bool,
    ) -> Rotation {
        let here = self.seated.iter().filter(|s| s.viewer.is_here());
        let seated: Vec<_> = here
            .map(|s| {
                (
                    s.viewer.station,
                    s.races + u32::from(racing(s.viewer.station)),
                )
            })
            .collect();
        let waiting: Vec<_> = self.waiting().collect();
        let places = self.places.get().saturating_sub(friends);
        rotate(&seated, &waiting, places, next)
    }

    /// Adds a finished race to those who drove in it.
    pub(crate) fn count_race(&mut self, raced: impl Fn(StationId) -> bool) {
        for seated in &mut self.seated {
            seated.races += u32::from(raced(seated.viewer.station));
        }
    }

    pub(crate) fn turn(&mut self, Rotation { seated, leaving }: Rotation) {
        self.seated.retain(|s| !leaving.contains(&s.viewer.station));
        for station in leaving {
            self.push(station);
        }
        for station in seated {
            if let Some(place) = self.waiting.iter().position(|v| v.station == station) {
                let viewer = self.waiting.remove(place);
                self.seated.push(Seated { viewer, races: 0 });
            }
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        !self.viewers().any(Viewer::is_here)
    }

    fn viewers(&self) -> impl Iterator<Item = &Viewer> {
        self.seated.iter().map(|s| &s.viewer).chain(&self.waiting)
    }
}

impl Viewer {
    fn is_here(&self) -> bool {
        self.presence == Presence::Here
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::HashSet;

    use proptest::prelude::*;
    use track::GRID_PLACES;

    use super::*;

    #[derive(Clone, Copy, Debug)]
    enum Action {
        Join,
        Lose(u32),
        ComeBack(u32),
        Remove(u32),
        Start(usize, usize, NextPlayers),
        StopRace,
    }

    fn action() -> impl Strategy<Value = Action> {
        let viewer = || 0..30_u32;
        let next = prop_oneof![3 => Just(NextPlayers::Rotate), 1 => Just(NextPlayers::Keep)];
        prop_oneof![
            6 => Just(Action::Join),
            2 => viewer().prop_map(Action::Lose),
            2 => viewer().prop_map(Action::ComeBack),
            1 => viewer().prop_map(Action::Remove),
            4 => (1..=GRID_PLACES, 0..=4_usize, next).prop_map(|(p, f, n)| Action::Start(p, f, n)),
            1 => Just(Action::StopRace),
        ]
    }

    proptest! {
        #[test]
        fn a_start_loses_nobody_and_does_what_was_announced(
            actions in prop::collection::vec(action(), 0..120),
        ) {
            let mut audience = Audience::new(StationId(u32::MAX));
            let mut joined = 0;
            let mut racing: HashSet<StationId> = HashSet::new();
            for action in actions {
                match action {
                    Action::Join => {
                        audience.push(StationId(joined));
                        joined += 1;
                    }
                    Action::Lose(v) => { audience.mark(StationId(v), Presence::Away); }
                    Action::ComeBack(v) => { audience.mark(StationId(v), Presence::Here); }
                    Action::Remove(v) => audience.remove(StationId(v)),
                    Action::StopRace => racing.clear(),
                    Action::Start(places, friends, next) => {
                        audience.open_places(GridSize::new(places).unwrap());
                        let here = |a: &Audience| a.seated().chain(a.waiting()).collect::<HashSet<_>>();
                        let before = here(&audience);
                        let announced = audience.next(friends, next, |s| racing.contains(&s));
                        audience.forget_away();
                        audience.count_race(|s| racing.contains(&s));
                        let rotation = audience.next(friends, next, |_| false);
                        prop_assert_eq!(&rotation, &announced);
                        audience.turn(rotation);
                        prop_assert!(audience.seated().eq(announced.seated));
                        prop_assert!(audience.seated().count() <= places.saturating_sub(friends));
                        prop_assert_eq!(here(&audience), before);
                        racing = audience.seated().collect();
                    }
                }
                let all: HashSet<_> = audience.viewers().map(|v| v.station).collect();
                prop_assert_eq!(all.len(), audience.viewers().count());
            }
        }
    }
}
