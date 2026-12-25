//! The sound card.

use std::num::NonZero;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::Duration;

use bevy::prelude::*;
use rodio::cpal::BufferSize;
use rodio::{
    ChannelCount, DeviceSinkBuilder, DeviceSinkError, MixerDeviceSink, SampleRate, Source,
};
use sound::{Acoustics, BLOCK, Frame, Mixer, RATE, Scene, Starter};

/// Samples the card asks for at once, 21 ms. Fewer would crackle on a busy computer.
const BUFFER: u32 = 1024;
/// More than the ticks a slow frame catches up.
const WAITING: usize = 32;
const STEREO: ChannelCount = NonZero::new(2).unwrap();
const SAMPLE_RATE: SampleRate = NonZero::new(RATE).unwrap();

#[derive(Resource)]
pub struct Output(MixerDeviceSink);

impl Output {
    /// None without a sound card, and the game goes on in silence.
    pub fn open() -> Option<Self> {
        let open = || -> Result<_, DeviceSinkError> {
            DeviceSinkBuilder::from_default_device()?
                .with_buffer_size(BufferSize::Fixed(BUFFER))
                .with_error_callback(|e| warn!("the sound stopped for a moment: {e}"))
                .open_sink_or_fallback()
        };
        match open() {
            Ok(mut card) => {
                card.log_on_drop(false);
                Some(Self(card))
            }
            Err(e) => {
                warn!("there will be no sound: {e}");
                None
            }
        }
    }

    pub(super) fn play(&self, starters: &[Starter], rays: Option<Receiver<Acoustics>>) -> Speaker {
        let (scenes, news) = sync_channel(WAITING);
        self.0.mixer().add(Stream {
            mixer: Mixer::new(starters),
            news,
            rays,
            block: [[0.0; 2]; BLOCK],
            at: 2 * BLOCK,
        });
        Speaker(scenes)
    }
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
