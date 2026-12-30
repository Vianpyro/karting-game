//! The file of a recording, little endian. It may come from anyone, so nothing is allocated from
//! the sizes it announces, only from the bytes it holds.

use input::{Button, DriveInput, DrivingMode, Pedal, Steer, Throw};
use sim::{
    Driver, Entrant, Fingerprint, Grid, GridSize, Items, KNOBS, KartId, Tuning, TuningError,
    Values, Vehicle,
};
use thiserror::Error;
use track::{Track, TrackError};

use crate::recording::{Intervention, MAX_TICKS, Recording, SECOND, Setup};

const MAGIC: [u8; 4] = *b"KART";
const FORMAT: u16 = 13;
pub(crate) const MAX_SOURCE: usize = 65_536;
const INPUT_BYTES: usize = 5;

#[derive(Debug, Error, PartialEq)]
pub enum DecodeError {
    #[error("this is not a recording")]
    NotARecording,
    #[error("the recording has format {0}, and this game reads format {FORMAT}")]
    Format(u16),
    #[error("the recording is cut short")]
    Truncated,
    #[error("the recording is followed by something else")]
    Trailing,
    #[error("the recording holds an impossible {0}")]
    Invalid(&'static str),
    #[error("the track of the recording cannot be used: {0}")]
    Track(#[from] TrackError),
    #[error("the tuning of the recording cannot be used: {0}")]
    Tuning(#[from] TuningError),
}

impl Recording {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.inputs.len() * INPUT_BYTES + 4096);
        out.extend(MAGIC);
        out.extend(FORMAT.to_le_bytes());
        put_length(&mut out, self.setup.source().len());
        out.extend(self.setup.source().bytes());
        out.push(self.setup.grid().get() as u8);
        for (one, place) in Vec::from(self.setup.entrants().clone()) {
            out.extend([one.vehicle as u8, one.driver as u8, place]);
        }
        out.push(items(self.setup.items()));
        put_tuning(&mut out, self.setup.tuning());
        put_length(&mut out, self.len());
        put_length(&mut out, self.interventions.len());
        for input in &self.inputs {
            out.extend(input.steer.get().to_le_bytes());
            out.push(flags(input));
        }
        for checkpoint in &self.checkpoints {
            out.extend(checkpoint.to_bits().to_le_bytes());
        }
        for (tick, change) in &self.interventions {
            put_length(&mut out, *tick);
            match change {
                Intervention::Tune(tuning) => {
                    out.push(0);
                    put_tuning(&mut out, tuning);
                }
                Intervention::Place { kart, distance } => {
                    out.extend([1, kart.index() as u8]);
                    out.extend(distance.to_le_bytes());
                }
                Intervention::Hold(kart) => out.extend([2, kart.index() as u8]),
            }
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let mut reader = Reader(bytes);
        if reader.take::<4>() != Ok(MAGIC) {
            return Err(DecodeError::NotARecording);
        }
        let format = u16::from_le_bytes(reader.take()?);
        if format != FORMAT {
            return Err(DecodeError::Format(format));
        }
        let length = reader.length(MAX_SOURCE, "track length")?;
        let source = std::str::from_utf8(reader.slice(length)?)
            .map_err(|_| DecodeError::Invalid("track text"))?;
        let grid = GridSize::new(reader.byte()?.into()).ok_or(DecodeError::Invalid("grid"))?;
        let karts: Result<Vec<_>, _> = (0..grid.get())
            .map(|_| Ok::<_, DecodeError>((reader.entrant()?, reader.byte()?)))
            .collect();
        let karts = Grid::try_from(karts?).map_err(|_| DecodeError::Invalid("grid"))?;
        let items = reader.items()?;
        let setup = Setup::new(source, karts, reader.tuning()?, items)?;

        let ticks = reader.length(MAX_TICKS, "duration")?;
        let changes = reader.length(usize::MAX, "number of changes")?;
        let mut recording = Self::new(setup);
        for _ in 0..ticks * grid.get() {
            recording.inputs.push(reader.input()?);
        }
        for _ in 0..ticks / SECOND {
            let bits = u64::from_le_bytes(reader.take()?);
            recording.checkpoints.push(Fingerprint::from_bits(bits));
        }
        if ticks == 0 && changes > 0 {
            return Err(DecodeError::Invalid("tick"));
        }
        let mut earliest = 0;
        for _ in 0..changes {
            let tick = reader.length(ticks - 1, "tick")?;
            if tick < earliest {
                return Err(DecodeError::Invalid("order of changes"));
            }
            earliest = tick;
            let change = reader.intervention(grid, recording.setup.track())?;
            recording.interventions.push((tick, change));
        }
        if !reader.0.is_empty() {
            return Err(DecodeError::Trailing);
        }
        Ok(recording)
    }
}

pub(crate) fn put_length(out: &mut Vec<u8>, length: usize) {
    out.extend((length as u32).to_le_bytes());
}

fn put_tuning(out: &mut Vec<u8>, tuning: &Tuning) {
    for knob in KNOBS {
        out.extend((knob.get)(tuning).to_le_bytes());
    }
}

pub(crate) fn items(items: Items) -> u8 {
    match items {
        Items::PutAway => 0,
        Items::Out => 1,
    }
}

/// Two bits for the pedal, one for drift, two for the item, one for the driving mode.
pub(crate) fn flags(input: &DriveInput) -> u8 {
    let pedal = match input.pedal {
        Pedal::Coast => 0,
        Pedal::Accelerate => 1,
        Pedal::Brake => 2,
    };
    let drift = match input.drift {
        Button::Up => 0,
        Button::Down => 1 << 2,
    };
    let item = match input.item {
        None => 0,
        Some(Throw::Forward) => 1 << 3,
        Some(Throw::Backward) => 2 << 3,
    };
    let driving = match input.driving {
        DrivingMode::Automatic => 0,
        DrivingMode::Manual => 1 << 5,
    };
    pedal + drift + item + driving
}

pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl<'a> Reader<'a> {
    pub(crate) fn slice(&mut self, length: usize) -> Result<&'a [u8], DecodeError> {
        let (taken, rest) = self
            .0
            .split_at_checked(length)
            .ok_or(DecodeError::Truncated)?;
        self.0 = rest;
        Ok(taken)
    }

    pub(crate) fn take<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let (taken, rest) = self.0.split_first_chunk().ok_or(DecodeError::Truncated)?;
        self.0 = rest;
        Ok(*taken)
    }

    pub(crate) fn byte(&mut self) -> Result<u8, DecodeError> {
        let [byte] = self.take()?;
        Ok(byte)
    }

    pub(crate) fn float(&mut self) -> Result<f32, DecodeError> {
        Ok(f32::from_le_bytes(self.take()?))
    }

    pub(crate) fn length(&mut self, most: usize, what: &'static str) -> Result<usize, DecodeError> {
        let length = u32::from_le_bytes(self.take()?) as usize;
        if length > most {
            return Err(DecodeError::Invalid(what));
        }
        Ok(length)
    }

    fn tuning(&mut self) -> Result<Tuning, DecodeError> {
        let mut values = Values::default();
        for knob in KNOBS {
            (knob.set)(&mut values, self.float()?);
        }
        Ok(Tuning::new(values)?)
    }

    pub(crate) fn items(&mut self) -> Result<Items, DecodeError> {
        match self.byte()? {
            0 => Ok(Items::PutAway),
            1 => Ok(Items::Out),
            _ => Err(DecodeError::Invalid("choice of items")),
        }
    }

    pub(crate) fn entrant(&mut self) -> Result<Entrant, DecodeError> {
        let vehicle = Vehicle::ALL.get(usize::from(self.byte()?));
        let driver = Driver::ALL.get(usize::from(self.byte()?));
        Ok(Entrant {
            vehicle: *vehicle.ok_or(DecodeError::Invalid("vehicle"))?,
            driver: *driver.ok_or(DecodeError::Invalid("driver"))?,
        })
    }

    fn input(&mut self) -> Result<DriveInput, DecodeError> {
        let angle = self.float()?;
        let steer = Steer::new(angle);
        if steer.get().to_bits() != angle.to_bits() {
            return Err(DecodeError::Invalid("steering"));
        }
        self.pressed(steer)
    }

    /// What is asked besides the steering, from its [`flags`].
    pub(crate) fn pressed(&mut self, steer: Steer) -> Result<DriveInput, DecodeError> {
        let flags = self.byte()?;
        Ok(DriveInput {
            steer,
            pedal: match flags & 0b11 {
                0 => Pedal::Coast,
                1 => Pedal::Accelerate,
                2 => Pedal::Brake,
                _ => return Err(DecodeError::Invalid("pedal")),
            },
            driving: if flags & 1 << 5 == 0 {
                DrivingMode::Automatic
            } else {
                DrivingMode::Manual
            },
            drift: if flags & 0b100 == 0 {
                Button::Up
            } else {
                Button::Down
            },
            item: match (flags & !(1 << 5)) >> 3 {
                0 => None,
                1 => Some(Throw::Forward),
                2 => Some(Throw::Backward),
                _ => return Err(DecodeError::Invalid("item")),
            },
        })
    }

    fn intervention(&mut self, grid: GridSize, track: &Track) -> Result<Intervention, DecodeError> {
        Ok(match self.byte()? {
            0 => Intervention::Tune(self.tuning()?),
            1 => {
                let (kart, distance) = (self.kart(grid)?, self.float()?);
                if !(0.0..track.length()).contains(&distance) {
                    return Err(DecodeError::Invalid("distance"));
                }
                Intervention::Place { kart, distance }
            }
            2 => Intervention::Hold(self.kart(grid)?),
            _ => return Err(DecodeError::Invalid("change")),
        })
    }

    pub(crate) fn kart(&mut self, grid: GridSize) -> Result<KartId, DecodeError> {
        let index = self.byte()?.into();
        grid.karts().nth(index).ok_or(DecodeError::Invalid("kart"))
    }
}
