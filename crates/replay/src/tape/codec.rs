//! The file of a tape, little endian. Players keep theirs, so every format ever released is read for
//! ever, and `tests/tapes` holds a file of each. It may come from anyone too, so nothing is allocated
//! from the sizes it announces.

use std::sync::Arc;

use glam::{Quat, Vec3};
use input::{DriveInput, Steer};
use sim::{
    Bag, Body, Boost, BoostCause, Brick, Charge, Drifter, Event, Grid, GridSize, Item, Items, Kart,
    KartEvent, KartId, Motion, Progress, Side, Slot, Snapshot, Tick,
};
use track::{Spot, Track, Way};

use super::{LAST, Label, Standing, Still, Tape};
use crate::codec::{DecodeError, MAX_SOURCE, Reader, flags, items, put_length};

const MAGIC: [u8; 4] = *b"TAPE";
/// The second one adds the walls that karts hit, the third one the karts that drift alone,
/// the fourth one tracks that are decorated, the fifth one tracks with storeys, and the last one
/// items.
const FORMAT: u16 = 6;
/// The first one with items.
const WITH_ITEMS: u16 = 6;
/// Of the name of a track.
const LONGEST_NAME: usize = 64;

/// For each unit, in the numbers of two bytes.
const TURN: f32 = 32_767.0;
const SPEED: f32 = 256.0;
const SPIN: f32 = 512.0;

/// Stands for no time.
const NEVER: u32 = u32::MAX;

impl Tape {
    pub fn encode(&self, label: &Label) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(MAGIC);
        out.extend(FORMAT.to_le_bytes());
        out.extend(label.raced_at.to_le_bytes());
        put_length(&mut out, label.track.len());
        out.extend(label.track.bytes());
        out.push(label.standings.len() as u8);
        for standing in &label.standings {
            out.push(standing.place);
            out.extend(standing.time.unwrap_or(f32::NAN).to_le_bytes());
        }
        put_length(&mut out, self.source.len());
        out.extend(self.source.bytes());
        out.extend([self.players.start as u8, self.grid.size().get() as u8]);
        for (one, place) in Vec::from(self.grid.clone()) {
            out.extend([one.vehicle as u8, one.driver as u8, place]);
        }
        out.push(items(self.items));
        put_length(&mut out, self.states.len());
        put_length(&mut out, self.events.len());
        for Still { state, asked } in &self.states {
            put_tick(&mut out, state.tick);
            for (kart, input) in state.karts.iter().zip(asked) {
                put_kart(&mut out, kart, state.tick);
                put_short(&mut out, input.steer.get(), TURN);
                out.push(flags(input));
                if self.items == Items::Out {
                    put_bag(&mut out, &kart.bag, state.tick);
                }
            }
            for back in &state.boxes {
                put_left(&mut out, *back, state.tick);
            }
        }
        for (tick, event) in &self.events {
            put_tick(&mut out, *tick);
            put_event(&mut out, event);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<(Self, Label), DecodeError> {
        let mut reader = Reader(bytes);
        let (format, label) = reader.head()?;
        let length = reader.length(MAX_SOURCE, "track length")?;
        let source = reader.text(length)?;
        let track = Arc::new(Track::parse(source)?);
        let first = usize::from(reader.byte()?);
        let size = GridSize::new(reader.byte()?.into()).ok_or(DecodeError::Invalid("grid"))?;
        let players = first..first + label.standings.len();
        if players.is_empty() || players.end > size.get() {
            return Err(DecodeError::Invalid("players"));
        }
        let karts: Result<Vec<_>, _> = (0..size.get())
            .map(|_| Ok::<_, DecodeError>((reader.entrant()?, reader.byte()?)))
            .collect();
        let grid = Grid::try_from(karts?).map_err(|_| DecodeError::Invalid("grid"))?;
        let items = if format < WITH_ITEMS {
            Items::PutAway
        } else {
            reader.items()?
        };
        let states = reader.length(LAST.count() as usize, "number of states")?;
        let events = reader.length(usize::MAX, "number of events")?;
        let mut tape = Self {
            source: source.into(),
            track,
            grid,
            items,
            players,
            states: Vec::new(),
            passing: None,
            events: Vec::new(),
        };
        let mut race = tape.race();
        for _ in 0..states {
            let tick = reader.tick()?;
            if tick > LAST {
                return Err(DecodeError::Invalid("length of the race"));
            }
            if tape
                .states
                .last()
                .is_some_and(|last| last.state.tick >= tick)
            {
                return Err(DecodeError::Invalid("order of states"));
            }
            let (mut karts, mut asked) = (Vec::new(), Vec::new());
            for _ in 0..size.get() {
                let mut kart = reader.kart_at(tick)?;
                asked.push(reader.asked()?);
                if items == Items::Out {
                    kart.bag = reader.bag(tick)?;
                }
                karts.push(kart);
            }
            let boxes: Result<_, _> = race.boxes().map(|_| reader.left(tick)).collect();
            let boxes = boxes?;
            let state = Snapshot { tick, karts, boxes };
            race.restore(&state)
                .map_err(|_| DecodeError::Invalid("state"))?;
            tape.states.push(Still { state, asked });
        }
        if tape.states.is_empty() {
            return Err(DecodeError::Invalid("number of states"));
        }
        for _ in 0..events {
            let tick = reader.tick()?;
            if tape.events.last().is_some_and(|(last, _)| *last > tick) {
                return Err(DecodeError::Invalid("order of events"));
            }
            tape.events.push((tick, reader.event(size)?));
        }
        if !reader.0.is_empty() {
            return Err(DecodeError::Trailing);
        }
        Ok((tape, label))
    }
}

impl Label {
    /// From the start of the file of a tape, without reading the rest.
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        Ok(Reader(bytes).head()?.1)
    }
}

fn put_tick(out: &mut Vec<u8>, tick: Tick) {
    out.extend(tick.count().to_le_bytes());
}

/// A number that does not fit becomes the closest one.
fn put_short(out: &mut Vec<u8>, value: f32, unit: f32) {
    out.extend(((value * unit).round() as i16).to_le_bytes());
}

fn put_shorts(out: &mut Vec<u8>, value: Vec3, unit: f32) {
    value
        .to_array()
        .into_iter()
        .for_each(|part| put_short(out, part, unit));
}

fn put_kart(out: &mut Vec<u8>, kart: &Kart, now: Tick) {
    let Kart {
        body,
        motion,
        progress,
        boost_until,
        // Nothing is simulated from a tape.
        steered: _,
        protected_until,
        finished,
        bag: _,
    } = kart;
    for part in body.position.to_array() {
        out.extend(part.to_le_bytes());
    }
    for part in body.orientation.to_array() {
        put_short(out, part, TURN);
    }
    put_shorts(out, body.velocity, SPEED);
    put_shorts(out, body.spin, SPIN);
    put_short(out, body.steer, TURN);
    let (kind, more) = match motion {
        Motion::OnGrid { pressed } => (0, pressed.map_or(NEVER, Tick::count)),
        // A landing looks like any other driving.
        Motion::Rolling | Motion::Landing => (1, 0),
        Motion::Drifting { side, charge, by } => match (by, side) {
            (Drifter::Player, Side::Left) => (2, charge.0),
            (Drifter::Player, Side::Right) => (3, charge.0),
            (Drifter::Kart, Side::Left) => (8, charge.0),
            (Drifter::Kart, Side::Right) => (9, charge.0),
        },
        Motion::Settling => (4, 0),
        // Where it left the road only matters to what comes next.
        Motion::Airborne { .. } => (5, 0),
        Motion::Stranded { since } => (6, since.count()),
        Motion::Respawning { until } => (7, until.count()),
        Motion::SpunOut { until } => (10, until.count()),
    };
    out.push(kind);
    out.extend(more.to_le_bytes());
    out.extend((progress.laps as i16).to_le_bytes());
    put_spot(out, progress.spot());
    put_left(out, *boost_until, now);
    put_left(out, *protected_until, now);
    out.extend(finished.map_or(NEVER, Tick::count).to_le_bytes());
}

fn put_left(out: &mut Vec<u8>, until: Tick, now: Tick) {
    let left = until.since(now).clamp(0, u16::MAX.into()) as u16;
    out.extend(left.to_le_bytes());
}

fn put_spot(out: &mut Vec<u8>, spot: Spot) {
    out.extend(spot.distance.to_le_bytes());
    out.push(match spot.way {
        Way::Lap => 0,
        Way::Fork(fork) => fork + 1,
    });
}

fn put_bag(out: &mut Vec<u8>, bag: &Bag, now: Tick) {
    let Bag {
        slot,
        bubble_until,
        brick,
    } = bag;
    match slot {
        Slot::Empty => out.push(0),
        Slot::Drawing { until } => {
            out.push(1);
            put_left(out, *until, now);
        }
        Slot::Holding(item) => out.push(2 + *item as u8),
    }
    put_left(out, *bubble_until, now);
    out.push(brick.is_some().into());
    if let Some(Brick {
        spot,
        offset,
        lands,
    }) = brick
    {
        put_spot(out, *spot);
        out.extend(offset.to_le_bytes());
        put_left(out, *lands, now);
    }
}

fn put_event(out: &mut Vec<u8>, event: &Event) {
    let (kart, event) = match event {
        Event::Contact {
            karts: [one, other],
            normal,
            speed,
        } => {
            out.extend([0, one.index() as u8, other.index() as u8]);
            for part in normal.to_array().into_iter().chain([*speed]) {
                out.extend(part.to_le_bytes());
            }
            return;
        }
        Event::Kart(kart, event) => (kart.index() as u8, event),
    };
    let boost = |boost: Boost| match boost {
        Boost::Small => 0,
        Boost::Large => 1,
    };
    match event {
        KartEvent::Boosted(BoostCause::Start) => out.extend([1, kart]),
        KartEvent::Boosted(BoostCause::Drift(size)) => out.extend([2, kart, boost(*size)]),
        KartEvent::Boosted(BoostCause::Pad) => out.extend([3, kart]),
        KartEvent::DriftStarted(Side::Left) => out.extend([4, kart]),
        KartEvent::DriftStarted(Side::Right) => out.extend([5, kart]),
        KartEvent::DriftEnded(None) => out.extend([6, kart]),
        KartEvent::DriftEnded(Some(size)) => out.extend([7, kart, boost(*size)]),
        KartEvent::LeftGround => out.extend([8, kart]),
        KartEvent::Landed => out.extend([9, kart]),
        KartEvent::Fell => out.extend([10, kart]),
        KartEvent::PutBack => out.extend([11, kart]),
        KartEvent::Returned => out.extend([12, kart]),
        KartEvent::Lap(laps) => {
            out.extend([13, kart]);
            out.extend((*laps as i16).to_le_bytes());
        }
        KartEvent::Finished => out.extend([14, kart]),
        KartEvent::Struck(speed) => {
            out.extend([15, kart]);
            out.extend(speed.to_le_bytes());
        }
    }
}

impl<'a> Reader<'a> {
    fn text(&mut self, length: usize) -> Result<&'a str, DecodeError> {
        let text = std::str::from_utf8(self.slice(length)?);
        text.map_err(|_| DecodeError::Invalid("text"))
    }

    /// The format, then what a list shows.
    fn head(&mut self) -> Result<(u16, Label), DecodeError> {
        if self.take::<4>() != Ok(MAGIC) {
            return Err(DecodeError::NotARecording);
        }
        let format = u16::from_le_bytes(self.take()?);
        if !(1..=FORMAT).contains(&format) {
            return Err(DecodeError::Format(format));
        }
        let raced_at = u64::from_le_bytes(self.take()?);
        let length = self.length(LONGEST_NAME, "name")?;
        let track = self.text(length)?.to_owned();
        let players = self.byte()?;
        let standings: Result<_, DecodeError> = (0..players)
            .map(|_| {
                Ok(Standing {
                    place: self.byte()?,
                    time: Some(self.float()?).filter(|time| time.is_finite()),
                })
            })
            .collect();
        let label = Label {
            raced_at,
            track,
            standings: standings?,
        };
        Ok((format, label))
    }

    fn tick(&mut self) -> Result<Tick, DecodeError> {
        Ok(Tick::new(u32::from_le_bytes(self.take()?)))
    }

    fn some_tick(&mut self) -> Result<Option<Tick>, DecodeError> {
        Ok(Some(self.tick()?).filter(|tick| tick.count() != NEVER))
    }

    fn short(&mut self, unit: f32) -> Result<f32, DecodeError> {
        Ok(f32::from(i16::from_le_bytes(self.take()?)) / unit)
    }

    fn vector(
        &mut self,
        part: impl Fn(&mut Self) -> Result<f32, DecodeError>,
    ) -> Result<Vec3, DecodeError> {
        Ok(Vec3::new(part(self)?, part(self)?, part(self)?))
    }

    fn kart_at(&mut self, now: Tick) -> Result<Kart, DecodeError> {
        let position = self.vector(Self::float)?;
        let turn = [(); 4].map(|()| self.short(TURN));
        let [x, y, z, w] = turn;
        let body = Body {
            position,
            // One that has no length stays so, and is refused with the state.
            orientation: Quat::from_xyzw(x?, y?, z?, w?).normalize(),
            velocity: self.vector(|part| part.short(SPEED))?,
            spin: self.vector(|part| part.short(SPIN))?,
            steer: self.short(TURN)?,
        };
        let (kind, more) = (self.byte()?, self.tick()?);
        let progress = Progress {
            laps: i16::from_le_bytes(self.take()?).into(),
            distance: self.float()?,
            way: self.way()?,
        };
        let drifting = |by, side| Motion::Drifting {
            side,
            charge: Charge(more.count()),
            by,
        };
        let motion = match kind {
            0 => Motion::OnGrid {
                pressed: Some(more).filter(|tick| tick.count() != NEVER),
            },
            1 => Motion::Rolling,
            2 => drifting(Drifter::Player, Side::Left),
            3 => drifting(Drifter::Player, Side::Right),
            4 => Motion::Settling,
            5 => Motion::Airborne {
                left: progress.spot(),
            },
            6 => Motion::Stranded { since: more },
            7 => Motion::Respawning { until: more },
            8 => drifting(Drifter::Kart, Side::Left),
            9 => drifting(Drifter::Kart, Side::Right),
            10 => Motion::SpunOut { until: more },
            _ => return Err(DecodeError::Invalid("motion")),
        };
        Ok(Kart {
            body,
            motion,
            progress,
            boost_until: self.left(now)?,
            steered: None,
            protected_until: self.left(now)?,
            finished: self.some_tick()?,
            bag: Bag::default(),
        })
    }

    fn left(&mut self, now: Tick) -> Result<Tick, DecodeError> {
        let left = u16::from_le_bytes(self.take()?);
        Ok(Tick::new(now.count().saturating_add(left.into())))
    }

    fn way(&mut self) -> Result<Way, DecodeError> {
        Ok(match self.byte()? {
            0 => Way::Lap,
            fork => Way::Fork(fork - 1),
        })
    }

    fn bag(&mut self, now: Tick) -> Result<Bag, DecodeError> {
        let slot = match self.byte()? {
            0 => Slot::Empty,
            1 => Slot::Drawing {
                until: self.left(now)?,
            },
            kind => {
                let item = Item::ALL.get(usize::from(kind) - 2);
                Slot::Holding(*item.ok_or(DecodeError::Invalid("item"))?)
            }
        };
        let bubble_until = self.left(now)?;
        let brick = match self.byte()? {
            0 => None,
            1 => Some(Brick {
                spot: Spot {
                    distance: self.float()?,
                    way: self.way()?,
                },
                offset: self.float()?,
                lands: self.left(now)?,
            }),
            _ => return Err(DecodeError::Invalid("brick")),
        };
        Ok(Bag {
            slot,
            bubble_until,
            brick,
        })
    }

    fn asked(&mut self) -> Result<DriveInput, DecodeError> {
        let steer = Steer::new(self.short(TURN)?);
        self.pressed(steer)
    }

    fn boost(&mut self) -> Result<Boost, DecodeError> {
        match self.byte()? {
            0 => Ok(Boost::Small),
            1 => Ok(Boost::Large),
            _ => Err(DecodeError::Invalid("boost")),
        }
    }

    fn event(&mut self, grid: GridSize) -> Result<Event, DecodeError> {
        let kind = self.byte()?;
        let kart: KartId = self.kart(grid)?;
        let event = match kind {
            0 => {
                return Ok(Event::Contact {
                    karts: [kart, self.kart(grid)?],
                    normal: self.vector(Self::measure)?,
                    speed: self.measure()?,
                });
            }
            1 => KartEvent::Boosted(BoostCause::Start),
            2 => KartEvent::Boosted(BoostCause::Drift(self.boost()?)),
            3 => KartEvent::Boosted(BoostCause::Pad),
            4 => KartEvent::DriftStarted(Side::Left),
            5 => KartEvent::DriftStarted(Side::Right),
            6 => KartEvent::DriftEnded(None),
            7 => KartEvent::DriftEnded(Some(self.boost()?)),
            8 => KartEvent::LeftGround,
            9 => KartEvent::Landed,
            10 => KartEvent::Fell,
            11 => KartEvent::PutBack,
            12 => KartEvent::Returned,
            13 => KartEvent::Lap(i16::from_le_bytes(self.take()?).into()),
            14 => KartEvent::Finished,
            15 => KartEvent::Struck(self.measure()?),
            _ => return Err(DecodeError::Invalid("event")),
        };
        Ok(Event::Kart(kart, event))
    }

    fn measure(&mut self) -> Result<f32, DecodeError> {
        let value = self.float()?;
        let is_finite = value.is_finite().then_some(value);
        is_finite.ok_or(DecodeError::Invalid("number"))
    }
}
