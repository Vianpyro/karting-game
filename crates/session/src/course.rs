use std::sync::Arc;

use track::{Catalog, Cup, CupId, Track, TrackError};

/// A track file that was read, and what it holds.
#[derive(Clone, Debug)]
pub struct Road {
    source: Arc<str>,
    track: Arc<Track>,
}

/// Where a cup is raced. A cup is one race for now, on the first of its tracks.
#[derive(Clone, Debug)]
pub struct Course {
    pub(crate) cup: CupId,
    road: Road,
}

/// Every cup, read once for all the rooms.
#[derive(Clone, Debug)]
pub struct Courses {
    first: Course,
    others: Arc<[Course]>,
}

impl Road {
    pub fn read(source: &str) -> Result<Self, TrackError> {
        Ok(Self {
            source: source.into(),
            track: Arc::new(Track::parse(source)?),
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn track(&self) -> &Arc<Track> {
        &self.track
    }
}

impl Course {
    fn of(cup: &Cup) -> Result<Self, TrackError> {
        Ok(Self {
            cup: cup.id.clone(),
            road: Road::read(&cup.first().source)?,
        })
    }

    pub fn cup(&self) -> &CupId {
        &self.cup
    }

    pub fn road(&self) -> &Road {
        &self.road
    }
}

impl Courses {
    pub fn of(catalog: &Catalog) -> Result<Self, TrackError> {
        let others: Result<_, _> = catalog.cups().skip(1).map(Course::of).collect();
        Ok(Self {
            first: Course::of(catalog.first())?,
            others: others?,
        })
    }

    pub fn first(&self) -> &Course {
        &self.first
    }

    pub fn find(&self, cup: &CupId) -> Option<&Course> {
        self.all().find(|course| course.cup == *cup)
    }

    /// The one that was read from this track file.
    pub fn read_from(&self, source: &str) -> Option<&Road> {
        let mut roads = self.all().map(Course::road);
        roads.find(|road| *road.source == *source)
    }

    pub(crate) fn all(&self) -> impl Iterator<Item = &Course> {
        std::iter::once(&self.first).chain(&*self.others)
    }
}
