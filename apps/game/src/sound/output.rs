//! The sound card, and those that can replace it.

use std::num::NonZero;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::Duration;

use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{IoTaskPool, Task};
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::cpal::{self, BufferSize};
use rodio::{
    ChannelCount, DeviceSinkBuilder, DeviceSinkError, MixerDeviceSink, SampleRate, Source,
};
use sound::{Acoustics, BLOCK, Frame, Mixer, RATE, Scene, Starter};

use crate::menu::Desk;
use crate::settings::Card;

/// Samples the card asks for at once, 21 ms. Fewer would crackle on a busy computer.
const BUFFER: u32 = 1024;
/// More than the ticks a slow frame catches up.
const WAITING: usize = 32;
const STEREO: ChannelCount = NonZero::new(2).unwrap();
const SAMPLE_RATE: SampleRate = NonZero::new(RATE).unwrap();

/// The cards plugged in when the settings were last opened. Asking the system takes a moment.
#[derive(Default, Resource)]
pub(crate) struct Cards {
    found: Vec<Card>,
    search: Option<Task<Vec<Card>>>,
}

impl Cards {
    pub(crate) fn all(&self) -> &[Card] {
        &self.found
    }
}

pub(super) fn look_for_cards(desk: Res<Desk>, mut was: Local<Desk>, mut cards: ResMut<Cards>) {
    let before = std::mem::replace(&mut *was, *desk);
    if before == Desk::Closed && *desk != Desk::Closed {
        cards.search = Some(IoTaskPool::get().spawn(async { plugged_in() }));
    }
    if let Some(found) = cards.search.as_mut().and_then(check_ready) {
        cards.found = found;
        cards.search = None;
    }
}

fn plugged_in() -> Vec<Card> {
    let devices = match cpal::default_host().output_devices() {
        Ok(devices) => devices,
        Err(e) => {
            warn!("the sound cards cannot be listed: {e}");
            return Vec::new();
        }
    };
    let cards = devices.filter_map(|device| {
        let id = device.id().ok()?.to_string();
        let name = device.description().ok()?.name().to_owned();
        is_a_card(&id).then_some(Card { id, name })
    });
    cards.collect()
}

/// ALSA lists each card a dozen times. Only this way in shares the card with other programs.
fn is_a_card(id: &str) -> bool {
    id.strip_prefix("alsa:")
        .is_none_or(|way| way.starts_with("sysdefault:CARD="))
}

#[derive(Resource)]
pub struct Output {
    chosen: Option<Card>,
    /// None without a sound card, and the game goes on in silence.
    sink: Option<MixerDeviceSink>,
}

impl Output {
    pub fn open(chosen: Option<&Card>) -> Self {
        let sink = open(chosen).or_else(|e| {
            let Some(card) = chosen else { return Err(e) };
            warn!("{} cannot play, the system chooses: {e}", card.name);
            open(None)
        });
        Self {
            chosen: chosen.cloned(),
            sink: sink
                .inspect_err(|e| warn!("there will be no sound: {e}"))
                .ok(),
        }
    }

    pub(super) fn is_for(&self, chosen: Option<&Card>) -> bool {
        self.chosen.as_ref() == chosen
    }

    pub(super) fn play(&self, starters: &[Starter], rays: Option<Receiver<Acoustics>>) -> Speaker {
        let (scenes, news) = sync_channel(WAITING);
        if let Some(sink) = &self.sink {
            sink.mixer().add(Stream {
                mixer: Mixer::new(starters),
                news,
                rays,
                block: [[0.0; 2]; BLOCK],
                at: 2 * BLOCK,
            });
        }
        Speaker(scenes)
    }
}

fn open(chosen: Option<&Card>) -> Result<MixerDeviceSink, DeviceSinkError> {
    let builder = match chosen {
        None => DeviceSinkBuilder::from_default_device()?,
        Some(card) => {
            let id = card.id.parse().ok();
            let device = id.and_then(|id| cpal::default_host().device_by_id(&id));
            DeviceSinkBuilder::from_device(device.ok_or(DeviceSinkError::NoDevice)?)?
        }
    };
    let mut sink = builder
        .with_buffer_size(BufferSize::Fixed(BUFFER))
        .with_error_callback(|e| warn!("the sound stopped for a moment: {e}"))
        .open_sink_or_fallback()?;
    sink.log_on_drop(false);
    Ok(sink)
}

/// Reaches the race that is played. Once dropped, that race fades out.
pub(super) struct Speaker(SyncSender<Scene>);

impl Speaker {
    pub(super) fn tell(&self, scene: Scene) {
        // A card that no longer plays reads nothing, and the race goes on without it.
        let _ = self.0.try_send(scene);
    }
}

struct Stream {
    mixer: Mixer,
    news: Receiver<Scene>,
    rays: Option<Receiver<Acoustics>>,
    block: [Frame; BLOCK],
    /// The next sample of the block.
    at: usize,
}

impl Stream {
    fn refill(&mut self) -> Option<()> {
        loop {
            match self.news.try_recv() {
                Ok(scene) => self.mixer.hear(scene),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) if self.mixer.is_silent() => return None,
                Err(TryRecvError::Disconnected) => {
                    self.mixer.stop();
                    break;
                }
            }
        }
        if let Some(found) = self.rays.as_ref().and_then(|rays| rays.try_iter().last()) {
            self.mixer.surround(found);
        }
        self.block = self.mixer.play();
        self.at = 0;
        Some(())
    }
}

impl Iterator for Stream {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at == 2 * BLOCK {
            self.refill()?;
        }
        let sample = self.block[self.at / 2][self.at % 2];
        self.at += 1;
        Some(sample)
    }
}

impl Source for Stream {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        STEREO
    }

    fn sample_rate(&self) -> SampleRate {
        SAMPLE_RATE
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
